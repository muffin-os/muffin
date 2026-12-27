#![no_std]
#![no_main]
extern crate alloc;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use kernel::cmdline::cmdline;
use kernel::driver::block::BlockDevices;
use kernel::driver::virtio::HalImpl;
use kernel::file::ext2::VirtualExt2Fs;
use kernel::file::vfs;
use kernel::limine::BASE_REVISION;
use kernel::mcore;
use kernel::mcore::mtask::process::mem::{MemoryRegion, PrivateMemoryRegion};
use kernel::mcore::mtask::process::tree::process_tree;
use kernel::mcore::mtask::process::{ExitOutcome, ParkOutcome, Process};
use kernel::mcore::mtask::scheduler::global::GlobalTaskQueue;
use kernel::mcore::mtask::task::Task;
use kernel::mcore::mtask::wait::WaitQueue;
use kernel::mem::address_space::AddressSpace;
use kernel::mem::heap::Heap;
use kernel::mem::phys::PhysicalMemory;
use kernel::mem::virt::{VirtualMemoryAllocator, VirtualMemoryHigherHalf};
use kernel::syscall::access::KernelAccess;
use kernel_abi::ProcessId;
use kernel_ext2::Ext2Fs;
use kernel_syscall::access::WaitAccess;
use kernel_syscall::wait::WaitTarget;
use kernel_vfs::CreateMode;
use kernel_vfs::path::{AbsolutePath, ROOT};
use kernel_virtual_memory::Segment;
use spin::Mutex;
use tracing::info;
use virtio_drivers::{BufferDirection, Hal};
use x86_64::registers::control::{Cr8, PriorityClass};
use x86_64::structures::paging::{Page, PageSize, PageTableFlags, PhysFrame, Size4KiB};
use x86_64::{PhysAddr, VirtAddr};

const COW_PAGE_COUNT: usize = 3;
const PAGE_SIZE: usize = Size4KiB::SIZE as usize;
const ORIGIN_PATTERN: [u8; COW_PAGE_COUNT] = [0xA5, 0x5A, 0xC3];
const ORIGIN_WRITER_BYTE: u8 = 0x11;
const CLONE_BYTE: u8 = 0x22;
const ORIGIN_BREAK_BYTE: u8 = 0x33;
const ORIGIN_RECLAIM_BYTE: u8 = 0x44;

static COW_REGION_BASE: AtomicU64 = AtomicU64::new(0);
static COW_REGION_READY: AtomicBool = AtomicBool::new(false);
static COW_WRITER_STARTED: AtomicBool = AtomicBool::new(false);
static COW_CLONED: AtomicBool = AtomicBool::new(false);
static COW_WRITER_DONE: AtomicBool = AtomicBool::new(false);
static COW_READER_STARTED: AtomicBool = AtomicBool::new(false);
static COW_CLONE_WROTE: AtomicBool = AtomicBool::new(false);
static COW_READER_DONE: AtomicBool = AtomicBool::new(false);
static COW_CLONE_DONE: AtomicBool = AtomicBool::new(false);
static COW_PROBE_DONE: AtomicBool = AtomicBool::new(false);

static VIRTIO_SHARE_DONE: AtomicBool = AtomicBool::new(false);

const ADOPTION_NAMES: [&str; 3] = ["adoption-ancestor", "adoption-parent", "adoption-child"];
static ADOPTION_PROCESSES: Mutex<Vec<Arc<Process>>> = Mutex::new(Vec::new());
static ADOPTION_STEPS: WaitQueue = WaitQueue::new();
static ADOPTION_BUILT: AtomicBool = AtomicBool::new(false);
static ADOPTION_CHECKED: AtomicBool = AtomicBool::new(false);
static ADOPTION_DONE: AtomicBool = AtomicBool::new(false);
static ADOPTION_CHILD: AtomicU64 = AtomicU64::new(0);

/// Boots the real kernel, mounts the root ext2 filesystem, then starts the
/// `init=` executable from the kernel cmdline as pid 1. The integration disks
/// put `test-init` there, which spawns every file in `/bin/tests`, reports
/// every outcome, then shuts the machine down.
#[unsafe(export_name = "kernel_main")]
unsafe extern "C" fn main() -> ! {
    assert!(BASE_REVISION.is_supported());

    kernel::init();

    {
        info!("mounting root filesystem");
        let root_block_device = BlockDevices::by_id(0).expect("should have block device with id 0");
        vfs()
            .write()
            .mount(
                ROOT,
                VirtualExt2Fs::from(
                    Ext2Fs::try_new(root_block_device).expect("should be able to create ext2fs"),
                ),
            )
            .expect("should be able to mount ext2fs at /");
    }

    // A kernel stack overflow cannot be provoked from userspace, so the trigger has
    // to live in the kernel. It is opt-in through a marker file so that the shared
    // test kernel stays generic, and so no other suite pays for it.
    if let Ok(marker) = AbsolutePath::try_new("/kernel-stack-overflow")
        && vfs().write().open(marker, CreateMode::Never).is_ok()
    {
        let task = Task::create_new(Process::root(), overflow_kernel_stack, ptr::null_mut())
            .expect("should be able to create the stack overflow task");
        kernel::serial_println!("test-kernel: kernel stack overflow armed");
        GlobalTaskQueue::enqueue(Box::pin(task));
    }

    // A mid-range map failure cannot be provoked from userspace either, so the
    // probe pre-maps one page to make `map_range` fail partway through.
    if AbsolutePath::try_new("/map-range-rollback")
        .is_ok_and(|marker| vfs().write().open(marker, CreateMode::Never).is_ok())
    {
        let flags = PageTableFlags::PRESENT | PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE;
        let window = VirtualMemoryHigherHalf
            .reserve(4)
            .expect("should be able to reserve the probe window");
        let first = Page::<Size4KiB>::containing_address(window.start);
        let blocker = PhysicalMemory::allocate_frame::<Size4KiB>().expect("should have a frame");
        AddressSpace::kernel()
            .map(first + 2, blocker, flags)
            .expect("should be able to pre-map the blocking page");
        let owned =
            PhysicalMemory::allocate_frames::<Size4KiB>(4).expect("should have four frames");
        assert!(
            AddressSpace::kernel()
                .map_range::<Size4KiB>(&*window, *owned, flags)
                .is_err(),
            "map_range should fail on the pre-mapped page"
        );
        let still_mapped = (0..2)
            .filter(|i| {
                AddressSpace::kernel()
                    .translate((first + *i).start_address())
                    .is_some()
            })
            .count();
        if let Some(frame) = AddressSpace::kernel().unmap(first + 2) {
            PhysicalMemory::deallocate_frame(frame);
        }
        kernel::serial_println!(
            "test-kernel: map-range rollback still_mapped={}",
            still_mapped
        );
    }

    // The heap's end bounds are kernel-internal, so this probe reports whether
    // a page past the heap end is mapped and whether the heap's last page is
    // reserved in the higher-half manager.
    if AbsolutePath::try_new("/heap-bounds")
        .is_ok_and(|marker| vfs().write().open(marker, CreateMode::Never).is_ok())
    {
        let end = Heap::bottom() + Heap::size() as u64;
        let past_end_mapped = AddressSpace::kernel().translate(end).is_some();
        let last_page = Segment::new(end - Size4KiB::SIZE, Size4KiB::SIZE);
        let last_page_reserved = VirtualMemoryHigherHalf.mark_as_reserved(last_page).is_err();
        kernel::serial_println!(
            "test-kernel: heap bounds past_end_mapped={} last_page_reserved={}",
            past_end_mapped,
            last_page_reserved
        );
    }

    // A backtrace without a panic shows the symbolization, because the
    // harness fails every run that panics.
    if AbsolutePath::try_new("/kernel-backtrace")
        .is_ok_and(|marker| vfs().write().open(marker, CreateMode::Never).is_ok())
    {
        probe_backtrace();
    }

    // Directory creation has no syscall yet, so the probe drives the vfs
    // directly and leaves a file behind for the host to read back.
    if AbsolutePath::try_new("/vfs-mkdir")
        .is_ok_and(|marker| vfs().write().open(marker, CreateMode::Never).is_ok())
    {
        match create_probe_directory_with_file() {
            Ok(()) => kernel::serial_println!("test-kernel: vfs-mkdir ok"),
            Err(e) => kernel::serial_println!("test-kernel: vfs-mkdir FAIL {}", e),
        }
    }

    // No syscall clones the memory regions of a process yet, so the probe
    // drives the clone directly. Only a task of pid 0 can map task stacks
    // and page tables, so this task creates every process and task.
    if AbsolutePath::try_new("/cow-clone")
        .is_ok_and(|marker| vfs().write().open(marker, CreateMode::Never).is_ok())
    {
        let origin =
            Process::create_new(Process::root(), "cow-origin".into(), None::<&AbsolutePath>);
        let clone = Process::create_new(Process::root(), "cow-clone".into(), None::<&AbsolutePath>);
        spawn_task(
            &origin,
            cow_origin,
            Arc::into_raw(clone.clone()).cast_mut().cast(),
        );
        spawn_task(&origin, cow_origin_writer, ptr::null_mut());
        spawn_task(&clone, cow_clone_task, ptr::null_mut());
        spawn_task(&clone, cow_clone_reader, ptr::null_mut());
        wait_for(&COW_PROBE_DONE);
    }

    // The virtio drivers share buffers during system calls, so the probe runs
    // in a process that has an address space of its own.
    if AbsolutePath::try_new("/virtio-share")
        .is_ok_and(|marker| vfs().write().open(marker, CreateMode::Never).is_ok())
    {
        let process = Process::create_new(
            Process::root(),
            "virtio-share".into(),
            None::<&AbsolutePath>,
        );
        spawn_task(&process, probe_virtio_share, ptr::null_mut());
        wait_for(&VIRTIO_SHARE_DONE);
    }

    let attach_exec_sibling = AbsolutePath::try_new("/exec-sibling")
        .is_ok_and(|marker| vfs().write().open(marker, CreateMode::Never).is_ok());
    let probe_adoption = AbsolutePath::try_new("/adoption-probe")
        .is_ok_and(|marker| vfs().write().open(marker, CreateMode::Never).is_ok());

    let init_path = cmdline()
        .init()
        .expect("should have init argument on cmdline");
    let path = AbsolutePath::try_new(init_path).expect("init path should be absolute");
    let init = if attach_exec_sibling || probe_adoption {
        let (proc, main_task) = Process::create_unscheduled(Process::root(), path)
            .expect("should be able to create init process");
        if attach_exec_sibling {
            let sibling = Task::create_new(&proc, exec_sibling, ptr::null_mut())
                .expect("should be able to create the exec sibling task");
            GlobalTaskQueue::enqueue(Box::pin(sibling));
            kernel::serial_println!("test-kernel: sibling attached pid={}", proc.pid());
        }
        if probe_adoption {
            probe_adopted_zombie(&proc);
        }
        GlobalTaskQueue::enqueue(Box::pin(main_task));
        proc
    } else {
        Process::create_from_executable(Process::root(), path)
            .expect("should be able to create init process")
    };
    kernel::serial_println!("test-kernel: init {} pid={}", init_path, init.pid());

    mcore::exit_bootstrap()
}

#[panic_handler]
fn rust_panic(info: &core::panic::PanicInfo) -> ! {
    handle_panic(info);
    loop {
        x86_64::instructions::hlt();
    }
}

fn handle_panic(info: &core::panic::PanicInfo) {
    use tracing::error;

    if let Some(location) = info.location() {
        error!(
            "kernel panicked at {}:{}:{}:",
            location.file(),
            location.line(),
            location.column(),
        );
    }
    error!("{}", info.message());

    error!("stack backtrace:");
    kernel::backtrace::with_backtrace(|frames| {
        for (index, frame) in frames.enumerate() {
            error!("  {index:>2}: {frame}");
        }
    });
}

/// Prints its own backtrace. It is never inlined, so its name is in a frame.
#[inline(never)]
fn probe_backtrace() {
    kernel::backtrace::with_backtrace(|frames| {
        for frame in frames {
            kernel::serial_println!("test-kernel: frame {}", frame);
        }
    });
    // Work after the walk keeps the call above from becoming a tail call. A
    // tail call pops this frame before the walk, which removes this function
    // from the backtrace in optimized builds.
    kernel::serial_println!("test-kernel: backtrace end");
}

/// Recurses until RSP walks into the kernel stack guard page.
extern "C" fn overflow_kernel_stack(_: *mut c_void) {
    // Each frame has to stay far below the 4 KiB guard page, or it could step
    // over it into unreserved virtual memory, where the fault is no longer
    // recognizable as a stack overflow. The volatile access keeps the frame
    // live, and the addition after the recursive call keeps it from becoming a
    // tail call the optimizer folds into a loop.
    #[inline(never)]
    #[expect(unconditional_recursion)]
    fn recurse(depth: u64) -> u64 {
        let mut frame = [depth; 8];
        unsafe { core::ptr::write_volatile(&raw mut frame[0], depth) };
        let deeper = recurse(depth.wrapping_add(1));
        unsafe { core::ptr::read_volatile(&raw const frame[0]) }.wrapping_add(deeper)
    }

    core::hint::black_box(recurse(0));
}

fn create_probe_directory_with_file() -> Result<(), String> {
    let vfs = vfs().read();
    vfs.create_directory(AbsolutePath::try_new("/probe").expect("should be a valid path"))
        .map_err(|e| format!("mkdir: {e}"))?;
    let file = vfs
        .open(
            AbsolutePath::try_new("/probe/f").expect("should be a valid path"),
            CreateMode::Exclusive,
        )
        .map_err(|e| format!("open: {e}"))?;
    file.write(b"made by the test kernel\n", 0)
        .map_err(|e| format!("write: {e}"))?;
    Ok(())
}

fn wait_for(flag: &AtomicBool) {
    while !flag.load(Ordering::Acquire) {
        x86_64::instructions::hlt();
    }
}

/// Runs `f` with the timer interrupt masked on this CPU. The timer vector
/// (`InterruptIndex::Timer`) is in priority class 2. The shootdown vector
/// (`InterruptIndex::TlbShootdown`) is in class 3 and still arrives.
/// Without the timer the scheduler never switches this CPU. The task stays
/// on this CPU. The CPU keeps its TLB entries.
fn with_timer_masked<R>(f: impl FnOnce() -> R) -> R {
    Cr8::write(Some(PriorityClass::PriorityClass2));
    let result = f();
    Cr8::write(None);
    result
}

fn page_ptr(index: usize) -> *mut u8 {
    (COW_REGION_BASE.load(Ordering::Acquire) as usize + index * PAGE_SIZE) as *mut u8
}

fn read_page(index: usize) -> u8 {
    // Safety: `page_ptr` points into a region of the current process.
    unsafe { ptr::read_volatile(page_ptr(index)) }
}

fn write_page(index: usize, byte: u8) {
    // Safety: see `read_page`.
    unsafe { ptr::write_volatile(page_ptr(index), byte) }
}

// The lookup reads the active page table, so each task calls it for its
// own process only.
fn page_frame(index: usize) -> String {
    let frame = Process::current()
        .address_space()
        .translate(VirtAddr::new(page_ptr(index) as u64));
    format!("{frame:?}")
}

fn spawn_task(process: &Arc<Process>, entry: extern "C" fn(*mut c_void), arg: *mut c_void) {
    let task =
        Task::create_new(process, entry, arg).expect("should be able to create a probe task");
    GlobalTaskQueue::enqueue(Box::pin(task));
}

extern "C" fn cow_origin(clone: *mut c_void) {
    // Safety: the main task created `clone` with `Arc::into_raw` for this
    // task alone.
    let clone = unsafe { Arc::from_raw(clone.cast_const().cast::<Process>()) };
    let process = Task::current().process().clone();
    let segment = process
        .vmm()
        .reserve(COW_PAGE_COUNT)
        .expect("should be able to reserve the cow pages");
    let region = PrivateMemoryRegion::new(
        segment,
        COW_PAGE_COUNT * PAGE_SIZE,
        PageTableFlags::PRESENT
            | PageTableFlags::WRITABLE
            | PageTableFlags::USER_ACCESSIBLE
            | PageTableFlags::NO_EXECUTE,
    );
    let region = process
        .memory_regions()
        .add_region(MemoryRegion::Private(region));
    COW_REGION_BASE.store(region.addr().as_u64(), Ordering::Release);
    for (index, byte) in ORIGIN_PATTERN.iter().enumerate() {
        write_page(index, *byte);
    }

    COW_REGION_READY.store(true, Ordering::Release);
    wait_for(&COW_WRITER_STARTED);

    let clone_vmm = clone.vmm();
    process
        .memory_regions()
        .clone_into(process.address_space(), clone.memory_regions(), &clone_vmm)
        .expect("should be able to clone the regions");
    COW_CLONED.store(true, Ordering::Release);
    wait_for(&COW_CLONE_DONE);

    let pages = [read_page(0), read_page(1), read_page(2)];
    if pages == [ORIGIN_WRITER_BYTE, ORIGIN_PATTERN[1], ORIGIN_PATTERN[2]] {
        kernel::serial_println!("test-kernel: cow origin isolated=ok");
    } else {
        kernel::serial_println!(
            "test-kernel: cow origin isolated=FAIL p0={:#x} p1={:#x} p2={:#x}",
            pages[0],
            pages[1],
            pages[2]
        );
    }

    let shared_frame = page_frame(2);
    write_page(2, ORIGIN_BREAK_BYTE);
    let page2 = read_page(2);
    let private_frame = page_frame(2);
    if page2 == ORIGIN_BREAK_BYTE {
        kernel::serial_println!(
            "test-kernel: cow origin break=ok frame_changed={}",
            shared_frame != private_frame
        );
    } else {
        kernel::serial_println!("test-kernel: cow origin break=FAIL p2={:#x}", page2);
    }

    let released_frame = page_frame(1);
    write_page(1, ORIGIN_RECLAIM_BYTE);
    let page1 = read_page(1);
    let reclaimed_frame = page_frame(1);
    if page1 == ORIGIN_RECLAIM_BYTE {
        kernel::serial_println!(
            "test-kernel: cow origin reclaim=ok frame_same={}",
            released_frame == reclaimed_frame
        );
    } else {
        kernel::serial_println!("test-kernel: cow origin reclaim=FAIL p1={:#x}", page1);
    }

    COW_PROBE_DONE.store(true, Ordering::Release);
}

/// This task keeps a writable TLB entry for page 0 until the clone exists.
/// Then it writes one time. The write must fault, because the clone demoted
/// the page.
extern "C" fn cow_origin_writer(_: *mut c_void) {
    wait_for(&COW_REGION_READY);
    with_timer_masked(|| {
        COW_WRITER_STARTED.store(true, Ordering::Release);
        while !COW_CLONED.load(Ordering::Acquire) {
            write_page(0, ORIGIN_PATTERN[0]);
        }
        write_page(0, ORIGIN_WRITER_BYTE);
    });
    COW_WRITER_DONE.store(true, Ordering::Release);
}

/// This task stays alive until the probe ends, so the origin's break of
/// page 2 finds the shared backing.
extern "C" fn cow_clone_task(_: *mut c_void) {
    wait_for(&COW_WRITER_DONE);
    wait_for(&COW_READER_STARTED);

    let pages = [read_page(0), read_page(1), read_page(2)];
    if pages == ORIGIN_PATTERN {
        kernel::serial_println!("test-kernel: cow clone shared_read=ok");
    } else {
        kernel::serial_println!(
            "test-kernel: cow clone shared_read=FAIL p0={:#x} p1={:#x} p2={:#x}",
            pages[0],
            pages[1],
            pages[2]
        );
    }

    let shared_frame = page_frame(1);
    write_page(1, CLONE_BYTE);
    let pages = [read_page(0), read_page(1), read_page(2)];
    let private_frame = page_frame(1);
    if pages == [ORIGIN_PATTERN[0], CLONE_BYTE, ORIGIN_PATTERN[2]] {
        kernel::serial_println!(
            "test-kernel: cow clone private_write=ok frame_changed={}",
            shared_frame != private_frame
        );
    } else {
        kernel::serial_println!(
            "test-kernel: cow clone private_write=FAIL p0={:#x} p1={:#x} p2={:#x}",
            pages[0],
            pages[1],
            pages[2]
        );
    }

    COW_CLONE_WROTE.store(true, Ordering::Release);
    wait_for(&COW_READER_DONE);
    COW_CLONE_DONE.store(true, Ordering::Release);
    wait_for(&COW_PROBE_DONE);
}

/// This task keeps a read-only TLB entry for page 1 until the clone wrote
/// the page. Then it reads one time. Without the shootdown this CPU reads
/// the old frame.
extern "C" fn cow_clone_reader(_: *mut c_void) {
    wait_for(&COW_WRITER_DONE);
    let page1 = with_timer_masked(|| {
        COW_READER_STARTED.store(true, Ordering::Release);
        while !COW_CLONE_WROTE.load(Ordering::Acquire) {
            read_page(1);
        }
        read_page(1)
    });
    if page1 == CLONE_BYTE {
        kernel::serial_println!("test-kernel: cow clone reader_sees_write=ok");
    } else {
        kernel::serial_println!(
            "test-kernel: cow clone reader_sees_write=FAIL p1={:#x}",
            page1
        );
    }
    COW_READER_DONE.store(true, Ordering::Release);
}

extern "C" fn probe_virtio_share(_: *mut c_void) {
    use BufferDirection::{Both, DeviceToDriver, DriverToDevice};

    // We leave frame 2 of the allocation out of the window, so a device that
    // continues past the end of frame 1 reads and writes a frame that no other
    // code uses.
    let first_frame = PhysicalMemory::allocate_frames::<Size4KiB>(4)
        .expect("should have four frames")
        .leak()
        .start;
    let window = MappedBytes::map_frames(&[first_frame, first_frame + 1, first_frame + 3]);
    let frame_gap_offset = 2 * PAGE_SIZE;
    let across_frame_gap = window.slice(frame_gap_offset - 20, 48);
    let full_page_across_frame_gap = window.slice(frame_gap_offset - 1, PAGE_SIZE);

    for (name, buffer) in [
        ("inside-page", window.slice(100, 48)),
        ("last-byte-of-page", window.slice(frame_gap_offset - 1, 1)),
        ("end-of-page", window.slice(frame_gap_offset - 48, 48)),
        ("contiguous-frames", window.slice(PAGE_SIZE - 20, 48)),
        ("two-full-pages", window.slice(0, 2 * PAGE_SIZE)),
        ("non-contiguous-frames", across_frame_gap),
        (
            "non-contiguous-two-bytes",
            window.slice(frame_gap_offset - 1, 2),
        ),
        ("non-contiguous-full-page", full_page_across_frame_gap),
    ] {
        probe_shared_buffer(name, buffer, Both);
    }
    for (name, direction) in [
        ("non-contiguous-to-device", DriverToDevice),
        ("non-contiguous-to-driver", DeviceToDriver),
    ] {
        probe_shared_buffer(name, across_frame_gap, direction);
    }

    // The bounce buffers of one direction are together larger than the heap,
    // so an allocation fails if `unshare` does not release them.
    for direction in [DriverToDevice, DeviceToDriver, Both] {
        for _ in 0..=Heap::size() / PAGE_SIZE {
            // Safety: a `MappedBytes` is not empty and stays mapped, and only
            // this task has `full_page_across_frame_gap`. `unshare` gets the
            // address that `share` returned for it.
            unsafe {
                let paddr = HalImpl::share(full_page_across_frame_gap.0, direction);
                HalImpl::unshare(paddr, full_page_across_frame_gap.0, direction);
            }
        }
    }
    kernel::serial_println!("test-kernel: virtio share released each bounce buffer");
    VIRTIO_SHARE_DONE.store(true, Ordering::Release);
}

fn probe_shared_buffer(name: &str, buffer: MappedBytes, direction: BufferDirection) {
    let len = buffer.0.len();
    let driver_pattern: Vec<u8> = (1..=0x7f).cycle().take(len).collect();
    let device_pattern: Vec<u8> = driver_pattern.iter().map(|byte| byte | 0x80).collect();
    let pattern_name = |bytes: &[u8]| {
        if bytes == driver_pattern {
            "driver"
        } else if bytes == device_pattern {
            "device"
        } else if bytes.iter().all(|byte| *byte == 0) {
            "zeros"
        } else {
            "other"
        }
    };

    buffer.write(&driver_pattern);
    // Safety: a `MappedBytes` is not empty and stays mapped, and only this
    // task has `buffer`.
    let phys_addr = PhysAddr::new(unsafe { HalImpl::share(buffer.0, direction) });
    let in_place =
        AddressSpace::kernel().translate(VirtAddr::from_ptr(buffer.0.as_ptr())) == Some(phys_addr);

    let shared_frames: Vec<PhysFrame> = PhysFrame::range_inclusive(
        PhysFrame::containing_address(phys_addr),
        PhysFrame::containing_address(phys_addr + (len as u64 - 1)),
    )
    .collect();
    let offset_in_frame = phys_addr.as_u64() as usize % PAGE_SIZE;
    let device_view = MappedBytes::map_frames(&shared_frames).slice(offset_in_frame, len);
    let device_found = pattern_name(&device_view.read());
    device_view.write(&device_pattern);

    // Safety: the conditions of `share` still hold, and `share` returned
    // `phys_addr` for `buffer`.
    unsafe { HalImpl::unshare(phys_addr.as_u64(), buffer.0, direction) };
    kernel::serial_println!(
        "test-kernel: virtio share {} in_place={} frame_count={} device_found={} driver_found={}",
        name,
        in_place,
        shared_frames.len(),
        device_found,
        pattern_name(&buffer.read())
    );
}

// Two mappings can have the same frame, and the compiler does not know that.
// Thus `read` and `write` are volatile.
#[derive(Clone, Copy)]
struct MappedBytes(NonNull<[u8]>);

impl MappedBytes {
    fn map_frames(frames: &[PhysFrame]) -> Self {
        assert!(!frames.is_empty());
        let window = VirtualMemoryHigherHalf
            .reserve(frames.len())
            .expect("should be able to reserve a window");
        // A mapper asserts that its address space is active, so we map through
        // the address space of the current process.
        let address_space = Process::current().address_space();
        let _kernel_half = AddressSpace::lock_kernel_half();
        address_space
            .map_range::<Size4KiB>(
                &*window,
                frames.iter().copied(),
                PageTableFlags::PRESENT | PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE,
            )
            .expect("should be able to map the window");
        let first_byte = NonNull::new(window.leak().start.as_mut_ptr())
            .expect("a reserved window should not start at null");
        let len = frames.len() * PAGE_SIZE;
        Self(NonNull::slice_from_raw_parts(first_byte, len))
    }

    fn slice(self, offset: usize, len: usize) -> Self {
        assert!(len > 0 && offset + len <= self.0.len());
        // Safety: the assertion keeps the slice inside these bytes.
        let first_byte = unsafe { self.0.cast::<u8>().add(offset) };
        Self(NonNull::slice_from_raw_parts(first_byte, len))
    }

    fn read(self) -> Vec<u8> {
        let first_byte = self.0.cast::<u8>();
        // Safety: each index is inside these bytes, which stay mapped because
        // `map_frames` leaks the window.
        (0..self.0.len())
            .map(|index| unsafe { first_byte.add(index).read_volatile() })
            .collect()
    }

    fn write(self, bytes: &[u8]) {
        assert_eq!(bytes.len(), self.0.len());
        let first_byte = self.0.cast::<u8>();
        for (index, byte) in bytes.iter().enumerate() {
            // Safety: the assertion keeps each index inside these bytes, which
            // stay mapped because `map_frames` leaks the window.
            unsafe { first_byte.add(index).write_volatile(*byte) };
        }
    }
}

/// Parks like a task blocked in a syscall, so the execve reaper must wake it
/// before it can observe the termination request.
extern "C" fn exec_sibling(_: *mut c_void) {
    let task = kernel::mcore::mtask::task::Task::current();
    let process = task.process().clone();
    match process.park_current_task(None, &[], || false) {
        ParkOutcome::Interrupted => {
            kernel::serial_println!("test-kernel: sibling terminating");
        }
        ParkOutcome::Ready => {
            kernel::serial_println!("test-kernel: sibling woke without a reap");
        }
    }
    // Returning falls into `Task::exit`, which the task stack seeds as the
    // return address.
}

/// Proves that a reaper wakes for a zombie that it adopts. The zombie's
/// parent belongs to another process, so the exit of that parent does not
/// notify pid 1 as a parent. Only the adoption can wake pid 1.
fn probe_adopted_zombie(init: &Arc<Process>) {
    assert_eq!(
        init.pid(),
        ProcessId::REAPER,
        "the probe needs init as pid 1"
    );
    spawn_task(init, adoption_builder, ptr::null_mut());
    wait_for_adoption_step(&ADOPTION_BUILT);
    let [ancestor, parent, child]: [Arc<Process>; 3] =
        core::mem::take(&mut *ADOPTION_PROCESSES.lock())
            .try_into()
            .expect("the builders should create one process for each name");
    child.set_exit_outcome(ExitOutcome::Exited(23));
    ADOPTION_CHILD.store(child.pid().as_u64(), Ordering::Release);
    drop(child);

    let waiter = Task::create_new(init, adoption_waiter, ptr::null_mut())
        .expect("should be able to create the adoption waiter task");
    GlobalTaskQueue::enqueue(Box::pin(waiter));
    wait_for_adoption_step(&ADOPTION_CHECKED);

    parent.set_exit_outcome(ExitOutcome::Exited(0));
    wait_for_adoption_step(&ADOPTION_DONE);

    let removed = {
        let mut tree = process_tree().write();
        [ancestor.pid(), parent.pid()].map(|pid| tree.processes.remove(&pid))
    };
    assert!(
        removed.iter().all(Option::is_some),
        "the probe processes should remain in the tree"
    );
    drop(removed);
    kernel::serial_println!("event-waits: adopted zombie ok");
}

/// Creates the next probe process as a child of the current process. A new
/// address space copies the active one, so only a task of the parent can
/// create the child.
extern "C" fn adoption_builder(_: *mut c_void) {
    let mut built = ADOPTION_PROCESSES.lock();
    let name = ADOPTION_NAMES[built.len()];
    let process = Process::create_new(Process::current(), name.into(), None::<&AbsolutePath>);
    built.push(process.clone());
    let is_complete = built.len() == ADOPTION_NAMES.len();
    drop(built);
    if is_complete {
        finish_adoption_step(&ADOPTION_BUILT);
    } else {
        spawn_task(&process, adoption_builder, ptr::null_mut());
    }
}

fn wait_for_adoption_step(step: &AtomicBool) {
    let outcome = Process::current()
        .park_current_task(None, &[&ADOPTION_STEPS], || step.load(Ordering::Acquire));
    assert!(
        matches!(outcome, ParkOutcome::Ready),
        "the adoption probe wait was interrupted"
    );
}

fn finish_adoption_step(step: &AtomicBool) {
    step.store(true, Ordering::Release);
    ADOPTION_STEPS.wake_all();
}

/// Waits as pid 1 through the real `WaitAccess` adapter.
extern "C" fn adoption_waiter(_: *mut c_void) {
    let access = KernelAccess::new();
    let init = Process::current();
    let (pid, group) = (init.pid(), init.process_group_id());
    let mut result = access.try_reap_child(pid, group, WaitTarget::AnyChild);
    assert!(
        matches!(result, Ok(None)),
        "the initial reap should find no outcome: {result:?}"
    );
    finish_adoption_step(&ADOPTION_CHECKED);

    while matches!(result, Ok(None)) {
        let waited = access.wait_for_child_change(|| {
            result = access.try_reap_child(pid, group, WaitTarget::AnyChild);
            !matches!(result, Ok(None))
        });
        if matches!(result, Ok(None)) {
            waited.expect("the child wait should not be interrupted");
        }
    }
    let reaped = result
        .expect("the reap should succeed")
        .expect("the reap should return the adopted child");
    assert_eq!(
        reaped.pid.as_u64(),
        ADOPTION_CHILD.load(Ordering::Acquire),
        "pid 1 should reap the adopted child"
    );
    assert_eq!(reaped.outcome, ExitOutcome::Exited(23));

    let second = access.try_reap_child(pid, group, WaitTarget::AnyChild);
    assert!(
        matches!(second, Ok(None)),
        "a second reap should find no exited child: {second:?}"
    );
    finish_adoption_step(&ADOPTION_DONE);
}

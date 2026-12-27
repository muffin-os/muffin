use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use core::ptr::NonNull;

use kernel_pci::PciAddress;
use kernel_virtual_memory::Segment;
use virtio_drivers::transport::pci::PciTransport;
use virtio_drivers::transport::pci::bus::{DeviceFunction, PciRoot};
use virtio_drivers::{BufferDirection, Hal};
use x86_64::structures::paging::frame::PhysFrameRangeInclusive;
use x86_64::structures::paging::{PageSize, PageTableFlags, PhysFrame, Size4KiB};
use x86_64::{PhysAddr, VirtAddr};

use crate::driver::pci::VirtIoCam;
use crate::mem::address_space::AddressSpace;
use crate::mem::phys::{OwnedPhysicalMemory, PhysicalMemory};
use crate::mem::virt::{VirtualMemoryAllocator, VirtualMemoryHigherHalf};
use crate::sync::IrqMutex;
use crate::{U64Ext, UsizeExt};

pub fn transport(addr: PciAddress, cam: &VirtIoCam) -> PciTransport {
    let mut root = PciRoot::new(cam.clone());
    PciTransport::new::<HalImpl, _>(
        &mut root,
        DeviceFunction {
            bus: addr.bus,
            device: addr.device,
            function: addr.function,
        },
    )
    .unwrap()
}

trait BufferDirectionExt {
    fn driver_can_write(&self) -> bool;
    fn device_can_write(&self) -> bool;
}

impl BufferDirectionExt for BufferDirection {
    fn driver_can_write(&self) -> bool {
        matches!(self, Self::DriverToDevice | Self::Both)
    }

    fn device_can_write(&self) -> bool {
        matches!(self, Self::DeviceToDriver | Self::Both)
    }
}

// `dma_alloc` panics in a system call, because the kernel address space is not
// active there. Thus we take a bounce buffer from the kernel heap. The frames of
// the heap are not always contiguous, so a bounce buffer is one page.
#[repr(align(4096))]
struct BouncePage([u8; Size4KiB::SIZE as usize]);

const _: () = assert!(align_of::<BouncePage>() == size_of::<BouncePage>());

static SHARED_BOUNCE_PAGES: IrqMutex<BTreeMap<PhysAddr, Box<BouncePage>>> =
    IrqMutex::new(BTreeMap::new());

fn address_of_contiguous_frames(buffer: NonNull<[u8]>) -> Option<PhysAddr> {
    let translate = |vaddr| {
        AddressSpace::kernel()
            .translate(vaddr)
            .expect("a shared buffer should be mapped")
    };
    let vaddr = VirtAddr::from_ptr(buffer.as_ptr());
    let phys_addr = translate(vaddr);
    let offset_of_second_page = Size4KiB::SIZE - u64::from(vaddr.page_offset());
    (offset_of_second_page..buffer.len().into_u64())
        .step_by(Size4KiB::SIZE.into_usize())
        .all(|offset| translate(vaddr + offset) == phys_addr + offset)
        .then_some(phys_addr)
}

pub struct HalImpl;

unsafe impl Hal for HalImpl {
    fn dma_alloc(pages: usize, _: BufferDirection) -> (u64, NonNull<u8>) {
        let frames = PhysicalMemory::allocate_frames::<Size4KiB>(pages).unwrap();
        let start_address = frames.start.start_address().as_u64();
        let segment = VirtualMemoryHigherHalf.reserve(pages).unwrap();
        AddressSpace::kernel()
            .map_range::<Size4KiB>(
                &*segment,
                frames.leak(),
                PageTableFlags::PRESENT | PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE,
            )
            .unwrap();
        let segment = segment.leak();
        let addr = NonNull::new(segment.start.as_mut_ptr::<u8>()).unwrap();
        unsafe {
            core::ptr::write_bytes(addr.as_ptr(), 0, pages * Size4KiB::SIZE.into_usize());
        }
        (start_address, addr)
    }

    unsafe fn dma_dealloc(paddr: u64, vaddr: NonNull<u8>, pages: usize) -> i32 {
        // Rebuild the owner dma_alloc leaked so the frames return to the
        // allocator, but only after nothing maps them any more.
        let frames = {
            let start = PhysFrame::containing_address(PhysAddr::new(paddr));
            let end = PhysFrame::containing_address(PhysAddr::new(
                paddr + (pages * Size4KiB::SIZE.into_usize()).into_u64() - 1,
            ));
            let range = PhysFrameRangeInclusive::<Size4KiB> { start, end };
            OwnedPhysicalMemory::from_physical_frame_range(range)
        };

        let segment = Segment::new(
            VirtAddr::from_ptr(vaddr.as_ptr()),
            pages.into_u64() * Size4KiB::SIZE,
        );
        unsafe {
            AddressSpace::kernel().unmap_range::<Size4KiB>(&segment, |_| {});
            let released = VirtualMemoryHigherHalf.release(segment);
            assert!(released, "segment should have been reserved");
        }

        drop(frames);

        0
    }

    unsafe fn mmio_phys_to_virt(paddr: u64, size: usize) -> NonNull<u8> {
        let frames = PhysFrameRangeInclusive::<Size4KiB> {
            start: PhysFrame::containing_address(PhysAddr::new(paddr)),
            end: PhysFrame::containing_address(PhysAddr::new(paddr + size.into_u64() - 1)),
        };

        let segment = VirtualMemoryHigherHalf
            .reserve(size.div_ceil(Size4KiB::SIZE.into_usize()))
            .unwrap();
        AddressSpace::kernel()
            .map_range::<Size4KiB>(
                &*segment,
                frames,
                PageTableFlags::PRESENT | PageTableFlags::WRITABLE,
            )
            .unwrap();
        let segment = segment.leak();
        NonNull::new(segment.start.as_mut_ptr::<u8>()).unwrap()
    }

    /// # Panics
    /// Panics if `buffer` is larger than one page and its frames are not
    /// contiguous.
    unsafe fn share(buffer: NonNull<[u8]>, direction: BufferDirection) -> u64 {
        if let Some(phys_addr) = address_of_contiguous_frames(buffer) {
            return phys_addr.as_u64();
        }

        // Safety: zero is a valid value of each byte of a `BouncePage`.
        let mut page = unsafe { Box::<BouncePage>::new_zeroed().assume_init() };
        let Some(bounce) = page.0.get_mut(..buffer.len()) else {
            panic!(
                "a buffer of {} bytes without contiguous frames should fit into one bounce page",
                buffer.len()
            );
        };
        if direction.driver_can_write() {
            // Safety: `Hal::share` requires a `buffer` that is valid and that
            // no other thread accesses during the call. `bounce` has the length
            // of `buffer` and is in a page that this call allocated, so the two
            // do not overlap.
            unsafe {
                core::ptr::copy_nonoverlapping(
                    buffer.as_ptr().cast::<u8>(),
                    bounce.as_mut_ptr(),
                    bounce.len(),
                );
            }
        }

        let phys_addr = AddressSpace::kernel()
            .translate(VirtAddr::from_ptr(&raw const *page))
            .expect("a bounce page should be mapped");
        SHARED_BOUNCE_PAGES
            .lock_without_interrupts()
            .insert(phys_addr, page);
        phys_addr.as_u64()
    }

    unsafe fn unshare(paddr: u64, buffer: NonNull<[u8]>, direction: BufferDirection) {
        let Some(page) = SHARED_BOUNCE_PAGES
            .lock_without_interrupts()
            .remove(&PhysAddr::new(paddr))
        else {
            return;
        };

        if direction.device_can_write() {
            let bounce = &page.0[..buffer.len()];
            // Safety: `Hal::unshare` requires a `buffer` that is valid and that
            // no other thread accesses during the call. `bounce` has the length
            // of `buffer` and is in a page that `share` allocated, so the two
            // do not overlap.
            unsafe {
                core::ptr::copy_nonoverlapping(
                    bounce.as_ptr(),
                    buffer.as_ptr().cast::<u8>(),
                    bounce.len(),
                );
            }
        }
    }
}

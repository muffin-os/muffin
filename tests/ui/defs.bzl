"""Macros for tests that look at the screen of a headless guest.

A test saves its screenshots in `bazel-testlogs/<package>/<name>/test.outputs/`.
"""

load("@rules_rust//rust:defs.bzl", "rust_test")
load("//bazel/rules:image.bzl", "ext2_image")

def _qemu_ui_test(name, iso, disk, srcs, deps, rustc_env):
    # Each test boots a guest with 4 CPUs and 4 GB, but Bazel reserves one CPU and
    # 300 MB for a large test. Without the resource tags, Bazel starts too many
    # guests at the same time, and the slowest one misses its deadline. The sandbox
    # hides `/dev/kvm` and the QEMU of the host. The timeout is longer than the
    # deadline of the harness, so that the harness can print the serial lines.
    #
    # The virgl GPU of the guest needs a DRM render node on the host. The
    # `requires-gpu` tag lets a host without one, such as the CI runner, skip the test.
    rust_test(
        name = name,
        srcs = srcs or [name + ".rs"],
        data = [
            iso,
            disk,
            "@ovmf//:x64_code",
            "@ovmf//:x64_vars",
            "@e2fsprogs//:debugfs",
            "@e2fsprogs//:e2fsck",
        ],
        edition = "2024",
        rustc_env = rustc_env | {
            "MUFFIN_TEST_ISO": "$(rootpath {})".format(iso),
            "MUFFIN_TEST_DISK": "$(rootpath {})".format(disk),
            "OVMF_X86_64_CODE": "$(rootpath @ovmf//:x64_code)",
            "OVMF_X86_64_VARS": "$(rootpath @ovmf//:x64_vars)",
            "MUFFIN_DEBUGFS": "$(rootpath @e2fsprogs//:debugfs)",
            "MUFFIN_E2FSCK": "$(rootpath @e2fsprogs//:e2fsck)",
        },
        size = "large",
        tags = [
            "no-sandbox",
            "requires-gpu",
            "resources:cpu:4",
            "resources:memory:4096",
        ],
        timeout = "moderate",
        deps = ["//tests/support"] + deps,
    )

def ui_test(
        name,
        files,
        services,
        contents = {},
        image_size = "256M",
        srcs = None,
        deps = [],
        rustc_env = {}):
    """Tests programs on a small disk that starts the compositor.

    The disk image is `<name>_disk`. Its programs are `opt` builds, and the file
    `/etc/muffin/ui-probe` makes them print their probe lines.

    Args:
      files: Destination path inside the image to a single-file target.
      services: The names of the programs that start after the compositor. The
        service `<service>` starts `/bin/<service>`, so `files` must have the
        key `bin/<service>`.
      contents: Destination path inside the image to literal file content.
      image_size: Filesystem size. The default holds several egui programs.
      srcs: The default is `<name>.rs`.
      deps: Crates that the test needs in addition to `//tests/support`.
    """
    for service in services:
        if "bin/" + service not in files:
            fail("the service {} needs the file bin/{}".format(service, service))

    ext2_image(
        name = name + "_disk",
        contents = {
            "etc/muffin/ui-probe": "",
            "etc/services/compositor.yaml": "exec: /bin/compositor\n",
        } | {
            "etc/services/{}.yaml".format(service): "exec: /bin/{}\nafter: [compositor]\n".format(service)
            for service in services
        } | contents,
        files = {
            "bin/compositor": "//userspace/compositor",
            "bin/init": "//userspace/services",
        } | files,
        image_size = image_size,
        optimized = True,
    )

    _qemu_ui_test(
        name = name,
        iso = "//tests/ui:test_iso",
        disk = ":{}_disk".format(name),
        srcs = srcs,
        deps = deps,
        rustc_env = rustc_env,
    )

def system_ui_test(
        name,
        disk = "//muffinos:disk",
        srcs = None,
        deps = [],
        rustc_env = {}):
    """Tests the full system. It boots `//muffinos:iso` and the main disk.

    Args:
      disk: The main disk, or a variant of it.
      srcs: The default is `<name>.rs`.
      deps: Crates that the test needs in addition to `//tests/support`.
    """
    _qemu_ui_test(
        name = name,
        iso = "//muffinos:iso",
        disk = disk,
        srcs = srcs,
        deps = deps,
        rustc_env = rustc_env,
    )

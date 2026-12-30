//! Rust port of `patches/android/aimapper/u_gralloc_aimapper.c` for Mesa.
//!
//! Exports the exact C ABI symbol `u_gralloc_aimapper_create` expected by Mesa's
//! `src/util/u_gralloc/u_gralloc.c`. Linked statically inside Turnip's
//! `libvulkan_freedreno.so` (packaged as `vulkan.adXXxx.so`), not shipped as a
//! separate library.
//!
//! Built `#![no_std]` (using only `core` and libc/Mesa symbols) so linking it into
//! Mesa's existing C/C++ link line requires no extra Rust runtime libraries.

#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]
#![allow(non_camel_case_types)]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;

/// Marker kept alive in .rodata so tests/CI can prove the Rust backend (and not
/// the C file) was linked into the final stripped driver binary.
pub const RUST_GRALLOC_MARKER: &[u8] = b"clarust-gralloc-aimapper-rs-v1\0";

/* ---------------------------------------------------------------------------
 * Constants mirrored from Mesa / Android / AOSP headers.
 * Verified at build time by NDK clang _Static_assert against Mesa's headers.
 * --------------------------------------------------------------------------- */

const MESA_LOG_WARN: c_int = 1; // enum mesa_log_level: ERROR=0, WARN=1, INFO=2
const MESA_LOG_INFO: c_int = 2;
const MESA_LOG_TAG: &[u8] = b"MESA\0";

const EINVAL: c_int = 22; // Linux/bionic EINVAL
const ENOMEM: c_int = 12; // Linux/bionic ENOMEM
const RTLD_NOW: c_int = 2; // bionic <dlfcn.h> RTLD_NOW

const AIMAPPER_VERSION_5: u32 = 5;

// StandardMetadataType.aidl
const SMT_LAYER_COUNT: i64 = 5;
const SMT_PIXEL_FORMAT_FOURCC: i64 = 7;
const SMT_PIXEL_FORMAT_MODIFIER: i64 = 8;
const SMT_ALLOCATION_SIZE: i64 = 10;
const SMT_COMPRESSION: i64 = 12;
const SMT_CHROMA_SITING: i64 = 14;
const SMT_PLANE_LAYOUTS: i64 = 15;
const SMT_DATASPACE: i64 = 17;

// Dataspace bit fields (android_dataspace_t)
const DS_STANDARD_MASK: u32 = 63u32 << 16;
const DS_STANDARD_BT709: u32 = 1u32 << 16;
const DS_STANDARD_BT2020: u32 = 6u32 << 16;
const DS_STANDARD_BT2020_CL: u32 = 7u32 << 16;
const DS_RANGE_MASK: u32 = 7u32 << 27;
const DS_RANGE_FULL: u32 = 1u32 << 27;

// ChromaSiting.aidl
const CHROMA_SITING_COSITED_HORIZONTAL: i64 = 3;
const CHROMA_SITING_COSITED_VERTICAL: i64 = 4;
const CHROMA_SITING_COSITED_BOTH: i64 = 5;

// gallium/include/mesa_interface.h
const DRI_YUV_COLOR_SPACE_ITU_REC601: c_int = 0x327F;
const DRI_YUV_COLOR_SPACE_ITU_REC709: c_int = 0x3280;
const DRI_YUV_COLOR_SPACE_ITU_REC2020: c_int = 0x3281;
const DRI_YUV_FULL_RANGE: c_int = 0x3282;
const DRI_YUV_NARROW_RANGE: c_int = 0x3283;
const DRI_YUV_CHROMA_SITING_0: c_int = 0x3284;
const DRI_YUV_CHROMA_SITING_0_5: c_int = 0x3285;

// include/drm-uapi/drm_fourcc.h
// DRM_FORMAT_MOD_INVALID = fourcc_mod_code(NONE, DRM_FORMAT_RESERVED), vendor NONE = 0.
const DRM_FORMAT_MOD_INVALID: u64 = (1u64 << 56) - 1;
// DRM_FORMAT_MOD_QCOM_COMPRESSED = fourcc_mod_code(QCOM, 1), vendor QCOM = 0x05.
const DRM_FORMAT_MOD_QCOM_COMPRESSED: u64 = (0x05u64 << 56) | 1;

const COMPRESSION_STD_NAME: &[u8] = b"android.hardware.graphics.common.Compression";

/* ---------------------------------------------------------------------------
 * C ABI types (offsets and sizes checked by unit tests and by NDK clang check).
 * --------------------------------------------------------------------------- */

type GetStandardMetadataFn =
    unsafe extern "C" fn(*const NativeHandle, i64, *mut c_void, usize) -> i32;

type GetBasicInfoFn = unsafe extern "C" fn(
    *mut UGralloc,
    *mut UGrallocBufferHandle,
    *mut UGrallocBufferBasicInfo,
) -> c_int;

type GetColorInfoFn = unsafe extern "C" fn(
    *mut UGralloc,
    *mut UGrallocBufferHandle,
    *mut UGrallocBufferColorInfo,
) -> c_int;

type GetFrontRenderingUsageFn =
    unsafe extern "C" fn(*mut UGralloc, *mut u64) -> c_int;

type DestroyFn = unsafe extern "C" fn(*mut UGralloc) -> c_int;

#[repr(C)]
pub struct NativeHandle {
    pub version: c_int,
    pub num_fds: c_int,
    pub num_ints: c_int,
    pub data: [c_int; 0],
}

impl NativeHandle {
    #[inline]
    unsafe fn fd(&self, idx: usize) -> c_int {
        unsafe {
            let p = ptr::addr_of!(self.data).cast::<c_int>();
            ptr::read_unaligned(p.add(idx))
        }
    }
}

#[repr(C)]
pub struct AIMapperV5 {
    pub import_buffer: *mut c_void,
    pub free_buffer: *mut c_void,
    pub get_transport_size: *mut c_void,
    pub lock: *mut c_void,
    pub unlock: *mut c_void,
    pub flush_locked_buffer: *mut c_void,
    pub reread_locked_buffer: *mut c_void,
    pub get_metadata: *mut c_void,
    pub get_standard_metadata: Option<GetStandardMetadataFn>,
    pub set_metadata: *mut c_void,
    pub set_standard_metadata: *mut c_void,
    pub list_supported_metadata_types: *mut c_void,
    pub dump_buffer: *mut c_void,
    pub dump_all_buffers: *mut c_void,
    pub get_reserved_region: *mut c_void,
}

// C: struct { alignas(alignof(max_align_t)) uint32_t version; AIMapperV5 v5; }
// alignas on the field aligns `version` to 16 at offset 0; v5 itself has align 8,
// so v5 sits at offset 8 and total size is 128 with struct alignment 16.
#[repr(C, align(16))]
pub struct AIMapper {
    pub version: u32,
    pub v5: AIMapperV5,
}

#[repr(C)]
pub struct UGrallocOps {
    pub get_buffer_basic_info: Option<GetBasicInfoFn>,
    pub get_buffer_color_info: Option<GetColorInfoFn>,
    pub get_front_rendering_usage: Option<GetFrontRenderingUsageFn>,
    pub destroy: Option<DestroyFn>,
}

#[repr(C)]
pub struct UGralloc {
    pub ops: UGrallocOps,
    pub kind: c_int,
}

#[repr(C)]
pub struct UGrallocBufferHandle {
    pub handle: *const NativeHandle,
    pub hal_format: c_int,
    pub pixel_stride: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct UGrallocBufferBasicInfo {
    pub drm_fourcc: u32,
    pub modifier: u64,
    pub num_planes: c_int,
    pub fds: [c_int; 4],
    pub offsets: [c_int; 4],
    pub strides: [c_int; 4],
    pub alloc_size: u64,
    pub layer_count: u64,
}

#[repr(C)]
pub struct UGrallocBufferColorInfo {
    pub yuv_color_space: c_int,
    pub sample_range: c_int,
    pub horizontal_siting: c_int,
    pub vertical_siting: c_int,
}

#[repr(C)]
struct AimMapperGralloc {
    base: UGralloc,
    mapper_lib: *mut c_void,
    mapper: *mut AIMapper,
}

// bionic <dirent.h>: ino_t (8), off64_t (8), d_reclen (2), d_type (1), d_name[256].
#[repr(C)]
struct Dirent {
    #[allow(dead_code)]
    d_ino: u64,
    #[allow(dead_code)]
    d_off: i64,
    #[allow(dead_code)]
    d_reclen: u16,
    #[allow(dead_code)]
    d_type: u8,
    d_name: [c_char; 256],
}

extern "C" {
    fn calloc(n: usize, size: usize) -> *mut c_void;
    fn malloc(size: usize) -> *mut c_void;
    fn free(p: *mut c_void);

    #[cfg(not(test))]
    fn abort() -> !;

    #[cfg(not(test))]
    fn opendir(name: *const c_char) -> *mut c_void;
    #[cfg(not(test))]
    fn readdir(dirp: *mut c_void) -> *mut Dirent;
    #[cfg(not(test))]
    fn closedir(dirp: *mut c_void) -> c_int;
    #[cfg(not(test))]
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    #[cfg(not(test))]
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;

    // Mesa libmesa_util (linked into libvulkan_freedreno.so).
    #[cfg(not(test))]
    fn mesa_log(level: c_int, tag: *const c_char, fmt: *const c_char, ...);
    // Mesa src/util/u_gralloc/u_gralloc_internal.c
    #[cfg(not(test))]
    fn get_fourcc_from_hal_format(native: c_int) -> c_int;
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    unsafe { abort() }
}

/* ---------------------------------------------------------------------------
 * Logging wrappers: call Mesa's variadic mesa_log with identical level/tag/fmt
 * in production; compiled to no-ops in host unit tests (test code runs the exact
 * same control flow and buffer writes as production).
 * --------------------------------------------------------------------------- */

#[inline]
unsafe fn logw0(fmt: &[u8]) {
    #[cfg(not(test))]
    unsafe {
        mesa_log(MESA_LOG_WARN, MESA_LOG_TAG.as_ptr() as *const c_char, fmt.as_ptr() as *const c_char);
    }
    #[cfg(test)]
    let _ = fmt;
}

#[inline]
unsafe fn logw_i32(fmt: &[u8], a: c_int) {
    #[cfg(not(test))]
    unsafe {
        mesa_log(MESA_LOG_WARN, MESA_LOG_TAG.as_ptr() as *const c_char, fmt.as_ptr() as *const c_char, a);
    }
    #[cfg(test)]
    let _ = (fmt, a);
}

#[inline]
unsafe fn logw_i64(fmt: &[u8], a: i64) {
    #[cfg(not(test))]
    unsafe {
        mesa_log(MESA_LOG_WARN, MESA_LOG_TAG.as_ptr() as *const c_char, fmt.as_ptr() as *const c_char, a);
    }
    #[cfg(test)]
    let _ = (fmt, a);
}

#[inline]
unsafe fn logw_2i32(fmt: &[u8], a: c_int, b: c_int) {
    #[cfg(not(test))]
    unsafe {
        mesa_log(MESA_LOG_WARN, MESA_LOG_TAG.as_ptr() as *const c_char, fmt.as_ptr() as *const c_char, a, b);
    }
    #[cfg(test)]
    let _ = (fmt, a, b);
}

#[inline]
unsafe fn logw_comp(fmt: &[u8], i: i64, n: i64, ok: bool) {
    #[cfg(not(test))]
    unsafe {
        mesa_log(
            MESA_LOG_WARN,
            MESA_LOG_TAG.as_ptr() as *const c_char,
            fmt.as_ptr() as *const c_char,
            i,
            n,
            ok as c_int,
        );
    }
    #[cfg(test)]
    let _ = (fmt, i, n, ok);
}

#[inline]
unsafe fn logi_compressed(compr_via_meta: bool, s1: c_int, o1: c_int, s0: c_int, o0: c_int) {
    #[cfg(not(test))]
    unsafe {
        let via = if compr_via_meta {
            b"COMPRESSION metadata\0".as_ptr() as *const c_char
        } else {
            b"plane signature\0".as_ptr() as *const c_char
        };
        mesa_log(
            MESA_LOG_INFO,
            MESA_LOG_TAG.as_ptr() as *const c_char,
            b"aimapper: compressed layout detected via %s (meta stride=%d @%d, data stride=%d @%d) - collapsing to 1 compressed plane\0".as_ptr() as *const c_char,
            via,
            s1,
            o1,
            s0,
            o0,
        );
    }
    #[cfg(test)]
    let _ = (compr_via_meta, s1, o1, s0, o0);
}

#[inline]
unsafe fn derive_fourcc_or_log(hal_format: c_int) -> Option<u32> {
    #[cfg(not(test))]
    unsafe {
        let derived = get_fourcc_from_hal_format(hal_format);
        if derived == -1 {
            logw_i32(
                b"aimapper: no fourcc from mapper and none for hal_format %d\0",
                hal_format,
            );
            return None;
        }
        Some(derived as u32)
    }
    #[cfg(test)]
    {
        // In unit tests emulate Mesa's HAL lookup failure for unknown format
        // unless the mock maps it (mock sets test_fourcc_override).
        match TEST_HAL_FOURCC.with(|c| *c.borrow()) {
            Some(v) => Some(v),
            None => {
                let _ = hal_format;
                None
            }
        }
    }
}

#[cfg(test)]
thread_local! {
    static TEST_HAL_FOURCC: core::cell::RefCell<Option<u32>> = const { core::cell::RefCell::new(None) };
}

/* ---------------------------------------------------------------------------
 * Metadata decoding (same framing as the C backend).
 * --------------------------------------------------------------------------- */

struct MdReader {
    p: *const u8,
    end: *const u8,
    ok: bool,
}

impl MdReader {
    unsafe fn take(&mut self, dst: *mut u8, n: usize) -> bool {
        unsafe {
            let rem = (self.end as usize).wrapping_sub(self.p as usize);
            if !self.ok || rem < n {
                self.ok = false;
                return false;
            }
            if !dst.is_null() && n > 0 {
                ptr::copy_nonoverlapping(self.p, dst, n);
            }
            self.p = (self.p as usize + n) as *const u8;
            true
        }
    }

    unsafe fn md_i64(&mut self) -> i64 {
        let mut v: i64 = 0;
        unsafe { self.take(&mut v as *mut i64 as *mut u8, 8) };
        v
    }

    unsafe fn take_str(&mut self, out: *mut c_char, out_size: usize) {
        unsafe {
            let len = self.md_i64();
            let rem = (self.end as isize - self.p as isize) as i64;
            if len < 0 || len > rem {
                self.ok = false;
                if out_size > 0 {
                    ptr::write(out, 0);
                }
                return;
            }
            if out_size > 0 {
                let max_copy = out_size - 1;
                let copy = if (len as usize) < max_copy { len as usize } else { max_copy };
                if copy > 0 {
                    ptr::copy_nonoverlapping(self.p, out.cast::<u8>(), copy);
                }
                ptr::write(out.add(copy), 0);
            }
            self.take(ptr::null_mut(), len as usize);
        }
    }

    unsafe fn skip_str(&mut self) {
        unsafe {
            let len = self.md_i64();
            let rem = (self.end as isize - self.p as isize) as i64;
            if len < 0 || len > rem {
                self.ok = false;
                return;
            }
            self.take(ptr::null_mut(), len as usize);
        }
    }

    unsafe fn header(&mut self, expect_type: i64) -> bool {
        unsafe {
            self.skip_str();
            if !self.ok {
                return false;
            }
            let t = self.md_i64();
            t == expect_type && self.ok
        }
    }
}

#[inline]
unsafe fn raw_get_std(gr: *const AimMapperGralloc) -> Option<GetStandardMetadataFn> {
    unsafe { (*(*gr).mapper).v5.get_standard_metadata }
}

unsafe fn md_fetch(
    gr: *const AimMapperGralloc,
    handle: *const NativeHandle,
    ty: i64,
    buf: *mut u8,
    buf_size: usize,
) -> i32 {
    unsafe {
        let fn_ptr = match raw_get_std(gr) {
            Some(f) => f,
            None => return -1,
        };
        let n = fn_ptr(handle, ty, buf.cast::<c_void>(), buf_size);
        if n < 0 || (n as usize) > buf_size {
            return -1;
        }
        n
    }
}

unsafe fn md_scalar(
    gr: *const AimMapperGralloc,
    handle: *const NativeHandle,
    ty: i64,
    out: *mut u8,
    out_size: usize,
) -> bool {
    unsafe {
        let mut buf = [0u8; 160];
        let n = md_fetch(gr, handle, ty, buf.as_mut_ptr(), buf.len());
        if n < 0 {
            return false;
        }
        let mut r = MdReader {
            p: buf.as_ptr(),
            end: buf.as_ptr().add(n as usize),
            ok: true,
        };
        if !r.header(ty) {
            return false;
        }
        r.take(out, out_size)
    }
}

unsafe fn md_compression(
    gr: *const AimMapperGralloc,
    handle: *const NativeHandle,
    name: *mut c_char,
    name_size: usize,
    value: *mut i64,
) -> bool {
    unsafe {
        let mut buf = [0u8; 256];
        let n = md_fetch(gr, handle, SMT_COMPRESSION, buf.as_mut_ptr(), buf.len());
        if n < 0 {
            return false;
        }
        let mut r = MdReader {
            p: buf.as_ptr(),
            end: buf.as_ptr().add(n as usize),
            ok: true,
        };
        if !r.header(SMT_COMPRESSION) {
            return false;
        }
        r.take_str(name, name_size);
        ptr::write(value, r.md_i64());
        r.ok
    }
}

/* ---------------------------------------------------------------------------
 * Pure plane-layout decoder (body of the plane loop from the C function).
 * --------------------------------------------------------------------------- */

enum PlaneDecodeErr {
    Header(i32),
    PlaneCount(i64),
    ComponentCount { i: i64, num_components: i64, ok: bool },
    FieldShort(i64),
}

unsafe fn decode_planes(
    r: &mut MdReader,
    got: i32,
    out_offsets: &mut [c_int; 4],
    out_strides: &mut [c_int; 4],
) -> Result<i64, PlaneDecodeErr> {
    unsafe {
        if !r.header(SMT_PLANE_LAYOUTS) {
            return Err(PlaneDecodeErr::Header(got));
        }

        let num_planes = r.md_i64();
        if !r.ok || num_planes <= 0 || num_planes > 4 {
            return Err(PlaneDecodeErr::PlaneCount(num_planes));
        }

        let mut i: i64 = 0;
        while i < num_planes && r.ok {
            let num_components = r.md_i64();
            if !r.ok || num_components < 0 || num_components > 16 {
                return Err(PlaneDecodeErr::ComponentCount {
                    i,
                    num_components,
                    ok: r.ok,
                });
            }

            let mut j: i64 = 0;
            while j < num_components && r.ok {
                r.skip_str(); // component type name
                r.md_i64(); // component type value
                r.md_i64(); // offsetInBits
                r.md_i64(); // sizeInBits
                j += 1;
            }

            let offset_bytes = r.md_i64();
            r.md_i64(); // sampleIncrementInBits
            let stride_bytes = r.md_i64();
            r.md_i64(); // widthInSamples
            r.md_i64(); // heightInSamples
            r.md_i64(); // totalSizeInBytes
            r.md_i64(); // horizontalSubsampling
            r.md_i64(); // verticalSubsampling

            if !r.ok {
                return Err(PlaneDecodeErr::FieldShort(i));
            }

            // num_planes is verified to be in 1..=4, so i is always in 0..4.
            ptr::write(out_offsets.as_mut_ptr().add(i as usize), offset_bytes as c_int);
            ptr::write(out_strides.as_mut_ptr().add(i as usize), stride_bytes as c_int);
            i += 1;
        }

        Ok(num_planes)
    }
}

#[inline]
fn cstr_eq_bytes(s: *const c_char, expected: &[u8]) -> bool {
    unsafe {
        let mut i = 0usize;
        loop {
            let c = ptr::read(s.add(i)) as u8;
            if c == 0 {
                return i == expected.len();
            }
            if i >= expected.len() || c != expected[i] {
                return false;
            }
            i += 1;
        }
    }
}

/* ---------------------------------------------------------------------------
 * ops
 * --------------------------------------------------------------------------- */

unsafe extern "C" fn aimapper_get_buffer_basic_info(
    gralloc: *mut UGralloc,
    hnd: *mut UGrallocBufferHandle,
    out: *mut UGrallocBufferBasicInfo,
) -> c_int {
    unsafe {
        let gr = gralloc as *mut AimMapperGralloc;
        let handle = (*hnd).handle;

        if handle.is_null() {
            logw0(b"aimapper: FAIL null handle\0");
            return -EINVAL;
        }

        let mut fourcc: u32 = 0;
        if !md_scalar(
            gr,
            handle,
            SMT_PIXEL_FORMAT_FOURCC,
            &mut fourcc as *mut u32 as *mut u8,
            core::mem::size_of::<u32>(),
        ) {
            logw0(b"aimapper: PIXEL_FORMAT_FOURCC unavailable\0");
            return -EINVAL;
        }

        if fourcc == 0 {
            match derive_fourcc_or_log((*hnd).hal_format) {
                Some(f) => fourcc = f,
                None => return -EINVAL,
            }
        }

        (*out).drm_fourcc = fourcc;

        let mut modifier: u64 = 0;
        if md_scalar(
            gr,
            handle,
            SMT_PIXEL_FORMAT_MODIFIER,
            &mut modifier as *mut u64 as *mut u8,
            core::mem::size_of::<u64>(),
        ) {
            (*out).modifier = modifier;
        } else {
            (*out).modifier = DRM_FORMAT_MOD_INVALID;
        }

        let get_std_md = match raw_get_std(gr) {
            Some(f) => f,
            None => return -EINVAL,
        };
        // C calls getStandardMetadata directly here (not md_fetch) with NULL,0.
        let need = get_std_md(handle, SMT_PLANE_LAYOUTS, ptr::null_mut(), 0);
        if need <= 0 {
            logw_i32(b"aimapper: PLANE_LAYOUTS unavailable (%d)\0", need);
            return -EINVAL;
        }

        let buf = malloc(need as usize) as *mut u8;
        if buf.is_null() {
            logw_i32(b"aimapper: FAIL malloc %d\0", need);
            return -ENOMEM;
        }

        let ret: c_int = 'body: {
            let got = md_fetch(gr, handle, SMT_PLANE_LAYOUTS, buf, need as usize);
            if got < 0 {
                logw_2i32(b"aimapper: FAIL PLANE_LAYOUTS fetch (need=%d got=%d)\0", need, got);
                break 'body -EINVAL;
            }

            let mut r = MdReader {
                p: buf,
                end: buf.add(got as usize),
                ok: true,
            };
            let num_planes_res = {
                let out_ref = &mut *out;
                decode_planes(&mut r, got, &mut out_ref.offsets, &mut out_ref.strides)
            };
            let mut num_planes = match num_planes_res {
                Ok(np) => np,
                Err(e) => {
                    match e {
                        PlaneDecodeErr::Header(g) => logw_i32(
                            b"aimapper: FAIL PLANE_LAYOUTS header framing (%d bytes)\0",
                            g,
                        ),
                        PlaneDecodeErr::PlaneCount(np) => {
                            logw_i64(b"aimapper: implausible plane count %ld\0", np)
                        }
                        PlaneDecodeErr::ComponentCount { i, num_components, ok } => logw_comp(
                            b"aimapper: FAIL plane %ld component count %ld (ok=%d)\0",
                            i,
                            num_components,
                            ok,
                        ),
                        PlaneDecodeErr::FieldShort(i) => {
                            logw_i64(b"aimapper: FAIL plane %ld field decode ran short\0", i)
                        }
                    }
                    break 'body -EINVAL;
                }
            };

            (*out).num_planes = num_planes as c_int;

            let mut compr_name = [0 as c_char; 128];
            let mut compr_value: i64 = 0;
            let have_compr = md_compression(
                gr,
                handle,
                compr_name.as_mut_ptr(),
                compr_name.len(),
                &mut compr_value,
            );
            let compr_says_compressed = have_compr
                && (compr_value != 0
                    || !cstr_eq_bytes(compr_name.as_ptr(), COMPRESSION_STD_NAME));

            let layout_says_ubwc = num_planes == 2
                && (*out).offsets[1] == 0
                && (*out).offsets[0] > 0
                && (*out).strides[1] < (*out).strides[0];

            if compr_says_compressed || layout_says_ubwc {
                logi_compressed(
                    compr_says_compressed,
                    (*out).strides[1],
                    (*out).offsets[1],
                    (*out).strides[0],
                    (*out).offsets[0],
                );

                (*out).offsets[0] = 0;
                (*out).offsets[1] = 0;
                (*out).strides[1] = 0;
                (*out).num_planes = 1;
                num_planes = 1;
                (*out).modifier = DRM_FORMAT_MOD_QCOM_COMPRESSED;
            }

            if (*handle).num_fds == 0 {
                logw0(b"aimapper: FAIL handle has no fds\0");
                break 'body -EINVAL;
            }

            if (*handle).num_fds as i64 >= num_planes {
                for i in 0..num_planes {
                    ptr::write(
                        (*out).fds.as_mut_ptr().add(i as usize),
                        (*handle).fd(i as usize),
                    );
                }
            } else {
                for i in 0..num_planes {
                    ptr::write((*out).fds.as_mut_ptr().add(i as usize), (*handle).fd(0));
                }
            }

            let mut layer_count: u64 = 0;
            if md_scalar(
                gr,
                handle,
                SMT_LAYER_COUNT,
                &mut layer_count as *mut u64 as *mut u8,
                core::mem::size_of::<u64>(),
            ) {
                (*out).layer_count = layer_count;
            }

            let mut alloc_size: u64 = 0;
            if md_scalar(
                gr,
                handle,
                SMT_ALLOCATION_SIZE,
                &mut alloc_size as *mut u64 as *mut u8,
                core::mem::size_of::<u64>(),
            ) {
                (*out).alloc_size = alloc_size;
            }

            0
        };

        free(buf as *mut c_void);
        ret
    }
}

unsafe extern "C" fn aimapper_get_buffer_color_info(
    gralloc: *mut UGralloc,
    hnd: *mut UGrallocBufferHandle,
    out: *mut UGrallocBufferColorInfo,
) -> c_int {
    unsafe {
        let gr = gralloc as *mut AimMapperGralloc;
        let handle = (*hnd).handle;

        if handle.is_null() {
            return -EINVAL;
        }

        (*out).yuv_color_space = DRI_YUV_COLOR_SPACE_ITU_REC601;
        (*out).sample_range = DRI_YUV_NARROW_RANGE;
        (*out).horizontal_siting = DRI_YUV_CHROMA_SITING_0_5;
        (*out).vertical_siting = DRI_YUV_CHROMA_SITING_0_5;

        let mut dataspace: u32 = 0;
        if md_scalar(
            gr,
            handle,
            SMT_DATASPACE,
            &mut dataspace as *mut u32 as *mut u8,
            core::mem::size_of::<u32>(),
        ) {
            match dataspace & DS_STANDARD_MASK {
                DS_STANDARD_BT709 => (*out).yuv_color_space = DRI_YUV_COLOR_SPACE_ITU_REC709,
                DS_STANDARD_BT2020 | DS_STANDARD_BT2020_CL => {
                    (*out).yuv_color_space = DRI_YUV_COLOR_SPACE_ITU_REC2020
                }
                _ => {}
            }
            if (dataspace & DS_RANGE_MASK) == DS_RANGE_FULL {
                (*out).sample_range = DRI_YUV_FULL_RANGE;
            }
        }

        let mut buf = [0u8; 160];
        let n = md_fetch(
            gr,
            handle,
            SMT_CHROMA_SITING,
            buf.as_mut_ptr(),
            core::mem::size_of_val(&buf),
        );
        if n > 0 {
            let mut r = MdReader {
                p: buf.as_ptr(),
                end: buf.as_ptr().add(n as usize),
                ok: true,
            };
            if r.header(SMT_CHROMA_SITING) {
                r.skip_str(); // ExtendableType.name
                let siting = r.md_i64();
                if r.ok {
                    match siting {
                        CHROMA_SITING_COSITED_HORIZONTAL => {
                            (*out).horizontal_siting = DRI_YUV_CHROMA_SITING_0
                        }
                        CHROMA_SITING_COSITED_VERTICAL => {
                            (*out).vertical_siting = DRI_YUV_CHROMA_SITING_0
                        }
                        CHROMA_SITING_COSITED_BOTH => {
                            (*out).horizontal_siting = DRI_YUV_CHROMA_SITING_0;
                            (*out).vertical_siting = DRI_YUV_CHROMA_SITING_0;
                        }
                        _ => {}
                    }
                }
            }
        }

        0
    }
}

unsafe extern "C" fn destroy_gralloc(gralloc: *mut UGralloc) -> c_int {
    // The mapper is owned by the vendor library; leave it loaded (process
    // singleton), free only our allocation — exactly like C's destroy().
    unsafe {
        free(gralloc as *mut AimMapperGralloc as *mut c_void);
    }
    0
}

/* ---------------------------------------------------------------------------
 * create
 * --------------------------------------------------------------------------- */

#[cfg(not(test))]
type SphalLoadFn = unsafe extern "C" fn(*const c_char, c_int) -> *mut c_void;
#[cfg(not(test))]
type LoadIMapperFn = unsafe extern "C" fn(*mut *mut AIMapper) -> i32;

#[cfg(not(test))]
unsafe fn load_vendor_mapper(sphal: SphalLoadFn, out_load: *mut LoadIMapperFn) -> *mut c_void {
    unsafe {
        let dirs: [*const c_char; 2] = [
            b"/vendor/lib64/hw\0".as_ptr() as *const c_char,
            b"/vendor/lib/hw\0".as_ptr() as *const c_char,
        ];
        for dir_path in dirs {
            let dir = opendir(dir_path);
            if dir.is_null() {
                continue;
            }
            loop {
                let ent = readdir(dir);
                if ent.is_null() {
                    break;
                }
                let name = ptr::addr_of!((*ent).d_name).cast::<c_char>();
                let name_len = {
                    let mut n = 0usize;
                    while n < 256 && ptr::read(name.add(n)) != 0 {
                        n += 1;
                    }
                    n
                };
                // strncmp(name, "mapper.", 7) == 0
                let mut prefix_ok = name_len >= 7;
                if prefix_ok {
                    for (k, &b) in b"mapper.".iter().enumerate() {
                        if ptr::read(name.add(k)) != b as c_char {
                            prefix_ok = false;
                            break;
                        }
                    }
                }
                if !prefix_ok || name_len < 4 {
                    continue;
                }
                // strcmp(name + len - 3, ".so") == 0
                let last3 = [
                    ptr::read(name.add(name_len - 3)),
                    ptr::read(name.add(name_len - 2)),
                    ptr::read(name.add(name_len - 1)),
                ];
                if last3 != [b'.' as c_char, b's' as c_char, b'o' as c_char] {
                    continue;
                }

                let lib = sphal(name, RTLD_NOW);
                if lib.is_null() {
                    continue;
                }
                let fn_ptr =
                    dlsym(lib, b"AIMapper_loadIMapper\0".as_ptr() as *const c_char);
                if !fn_ptr.is_null() {
                    closedir(dir);
                    ptr::write(
                        out_load,
                        core::mem::transmute::<*mut c_void, LoadIMapperFn>(fn_ptr),
                    );
                    return lib;
                }
            }
            closedir(dir);
        }
        ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn u_gralloc_aimapper_create() -> *mut UGralloc {
    #[cfg(test)]
    {
        return ptr::null_mut();
    }

    #[cfg(not(test))]
    unsafe {
        // Keep the Rust marker address in a live volatile load so .rodata keeps
        // it through --gc-sections and strip.
        ptr::read_volatile(RUST_GRALLOC_MARKER.as_ptr());

        let vndk = dlopen(b"libvndksupport.so\0".as_ptr() as *const c_char, RTLD_NOW);
        if vndk.is_null() {
            return ptr::null_mut();
        }

        let sphal_ptr = dlsym(
            vndk,
            b"android_load_sphal_library\0".as_ptr() as *const c_char,
        );
        if sphal_ptr.is_null() {
            return ptr::null_mut();
        }
        let sphal: SphalLoadFn = core::mem::transmute::<*mut c_void, SphalLoadFn>(sphal_ptr);

        let mut load_slot: LoadIMapperFn = core::mem::transmute::<*mut c_void, LoadIMapperFn>(
            ptr::null_mut(),
        );
        let lib = load_vendor_mapper(sphal, &mut load_slot);
        if lib.is_null() {
            return ptr::null_mut();
        }
        let load: LoadIMapperFn = load_slot;

        let mut mapper: *mut AIMapper = ptr::null_mut();
        if load(&mut mapper) != 0 || mapper.is_null() {
            return ptr::null_mut();
        }

        create_from_mapper(lib, mapper)
    }
}

/// Tail of C's `u_gralloc_aimapper_create` once `load(&mapper)` succeeded:
/// version/symbol checks, allocation, vtable wiring, and info log.
unsafe fn create_from_mapper(lib: *mut c_void, mapper: *mut AIMapper) -> *mut UGralloc {
    unsafe {
        if mapper.is_null() {
            return ptr::null_mut();
        }

        if (*mapper).version < AIMAPPER_VERSION_5 {
            #[cfg(not(test))]
            mesa_log(
                MESA_LOG_WARN,
                MESA_LOG_TAG.as_ptr() as *const c_char,
                b"aimapper: version %u is below 5, declining\0".as_ptr() as *const c_char,
                (*mapper).version,
            );
            return ptr::null_mut();
        }

        if (*mapper).v5.get_standard_metadata.is_none() {
            return ptr::null_mut();
        }

        let gr = calloc(1, core::mem::size_of::<AimMapperGralloc>()) as *mut AimMapperGralloc;
        if gr.is_null() {
            return ptr::null_mut();
        }

        (*gr).mapper_lib = lib;
        (*gr).mapper = mapper;

        (*gr).base.ops.get_buffer_basic_info = Some(aimapper_get_buffer_basic_info);
        (*gr).base.ops.get_buffer_color_info = Some(aimapper_get_buffer_color_info);
        (*gr).base.ops.get_front_rendering_usage = None;
        (*gr).base.ops.destroy = Some(destroy_gralloc);

        #[cfg(not(test))]
        mesa_log(
            MESA_LOG_INFO,
            MESA_LOG_TAG.as_ptr() as *const c_char,
            b"Using IMapper v5 stable-C API via SP-HAL\0".as_ptr() as *const c_char,
        );

        &mut (*gr).base as *mut UGralloc
    }
}

/* ---------------------------------------------------------------------------
 * Unit tests (host `cargo test`)
 * --------------------------------------------------------------------------- */

#[cfg(test)]
mod tests {
    #![allow(unused_unsafe)]
    use super::*;
    use core::mem::{size_of, MaybeUninit};

    fn field_offset<T, U>(f: unsafe fn(&T) -> &U) -> usize {
        let base = MaybeUninit::<T>::uninit();
        let bptr = base.as_ptr();
        unsafe {
            let r = f(&*bptr);
            (r as *const U as usize) - (bptr as usize)
        }
    }

    #[test]
    fn abi_layouts_match_c() {
        assert_eq!(size_of::<UGrallocOps>(), 32);
        assert_eq!(size_of::<UGralloc>(), 40);
        assert_eq!(field_offset(|s: &UGralloc| &s.kind), 32);

        assert_eq!(size_of::<UGrallocBufferHandle>(), 16);
        assert_eq!(field_offset(|s: &UGrallocBufferHandle| &s.handle), 0);
        assert_eq!(field_offset(|s: &UGrallocBufferHandle| &s.hal_format), 8);
        assert_eq!(field_offset(|s: &UGrallocBufferHandle| &s.pixel_stride), 12);

        assert_eq!(size_of::<UGrallocBufferBasicInfo>(), 88);
        assert_eq!(field_offset(|s: &UGrallocBufferBasicInfo| &s.drm_fourcc), 0);
        assert_eq!(field_offset(|s: &UGrallocBufferBasicInfo| &s.modifier), 8);
        assert_eq!(field_offset(|s: &UGrallocBufferBasicInfo| &s.num_planes), 16);
        assert_eq!(field_offset(|s: &UGrallocBufferBasicInfo| &s.fds), 20);
        assert_eq!(field_offset(|s: &UGrallocBufferBasicInfo| &s.offsets), 36);
        assert_eq!(field_offset(|s: &UGrallocBufferBasicInfo| &s.strides), 52);
        assert_eq!(field_offset(|s: &UGrallocBufferBasicInfo| &s.alloc_size), 72);
        assert_eq!(field_offset(|s: &UGrallocBufferBasicInfo| &s.layer_count), 80);

        assert_eq!(size_of::<UGrallocBufferColorInfo>(), 16);
        assert_eq!(size_of::<Option<GetStandardMetadataFn>>(), 8);
        assert_eq!(size_of::<AIMapperV5>(), 120);
        assert_eq!(size_of::<AIMapper>(), 128);
        assert_eq!(core::mem::align_of::<AIMapper>(), 16);
        assert_eq!(field_offset(|s: &AIMapper| &s.version), 0);
        assert_eq!(field_offset(|s: &AIMapper| &s.v5), 8);

        assert_eq!(size_of::<NativeHandle>(), 12);
        assert_eq!(size_of::<Dirent>(), 280);
        assert_eq!(field_offset(|s: &Dirent| &s.d_name), 19);

        assert_eq!(DRM_FORMAT_MOD_INVALID, 0x00ffffffffffffff);
        assert_eq!(DRM_FORMAT_MOD_QCOM_COMPRESSED, 0x0500000000000001);
        assert_eq!(size_of::<AimMapperGralloc>(), 56);
        assert_eq!(field_offset(|s: &AimMapperGralloc| &s.mapper_lib), 40);
        assert_eq!(field_offset(|s: &AimMapperGralloc| &s.mapper), 48);
    }

    fn frame(ty: i64, payload: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        let name = b"std.Meta";
        v.extend_from_slice(&(name.len() as i64).to_ne_bytes());
        v.extend_from_slice(name);
        v.extend_from_slice(&ty.to_ne_bytes());
        v.extend_from_slice(payload);
        v
    }

    fn extendable(ty: i64, name: &[u8], value: i64) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&(name.len() as i64).to_ne_bytes());
        p.extend_from_slice(name);
        p.extend_from_slice(&value.to_ne_bytes());
        frame(ty, &p)
    }

    fn planes_payload(planes: &[(i64, i64)]) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&(planes.len() as i64).to_ne_bytes());
        for &(off, stride) in planes {
            p.extend_from_slice(&0i64.to_ne_bytes()); // num_components = 0
            for v in [off, 0, stride, 1000, 1000, 1_000_000, 1, 1] {
                p.extend_from_slice(&v.to_ne_bytes());
            }
        }
        frame(SMT_PLANE_LAYOUTS, &p)
    }

    struct MockMapper {
        fourcc: Option<u32>,
        modifier: Option<u64>,
        planes: Option<Vec<u8>>,
        compression: Option<Vec<u8>>,
        layer_count: Option<u64>,
        alloc_size: Option<u64>,
        dataspace: Option<u32>,
        chroma_siting: Option<Vec<u8>>,
    }

    unsafe extern "C" fn mock_get_std(
        _h: *const NativeHandle,
        ty: i64,
        dst: *mut c_void,
        size: usize,
    ) -> i32 {
        unsafe {
            // Retrieve MockMapper pointer stored in a thread-local slot set before call.
            let mock_ptr = MOCK_PTR.with(|m| m.get());
            if mock_ptr.is_null() {
                return -1;
            }
            let m = &*mock_ptr;
            let data: Option<Vec<u8>> = match ty {
                SMT_PIXEL_FORMAT_FOURCC => m.fourcc.map(|v| frame(SMT_PIXEL_FORMAT_FOURCC, &v.to_ne_bytes())),
                SMT_PIXEL_FORMAT_MODIFIER => m.modifier.map(|v| frame(SMT_PIXEL_FORMAT_MODIFIER, &v.to_ne_bytes())),
                SMT_PLANE_LAYOUTS => {
                    if dst.is_null() {
                        return m.planes.as_ref().map(|v| v.len() as i32).unwrap_or(-1);
                    }
                    m.planes.clone()
                }
                SMT_COMPRESSION => m.compression.clone(),
                SMT_LAYER_COUNT => m.layer_count.map(|v| frame(SMT_LAYER_COUNT, &v.to_ne_bytes())),
                SMT_ALLOCATION_SIZE => m.alloc_size.map(|v| frame(SMT_ALLOCATION_SIZE, &v.to_ne_bytes())),
                SMT_DATASPACE => m.dataspace.map(|v| frame(SMT_DATASPACE, &v.to_ne_bytes())),
                SMT_CHROMA_SITING => m.chroma_siting.clone(),
                _ => None,
            };
            match data {
                None => -1,
                Some(b) => {
                    if dst.is_null() || size < b.len() {
                        return b.len() as i32;
                    }
                    ptr::copy_nonoverlapping(b.as_ptr(), dst as *mut u8, b.len());
                    b.len() as i32
                }
            }
        }
    }

    thread_local! {
        static MOCK_PTR: core::cell::Cell<*const MockMapper> = const { core::cell::Cell::new(ptr::null()) };
    }

    struct TestRig {
        #[allow(dead_code)]
        mapper: Box<AIMapper>, // Box keeps a stable heap address for gr.mapper
        mock: MockMapper,
        gr: AimMapperGralloc,
        native_storage: Vec<i32>, // [version, numFds, numInts, fd0, fd1, ...]
    }

    impl TestRig {
        fn new(mock: MockMapper, fds: &[i32]) -> Self {
            let mut mapper = Box::new(AIMapper {
                version: 5,
                v5: AIMapperV5 {
                    import_buffer: ptr::null_mut(),
                    free_buffer: ptr::null_mut(),
                    get_transport_size: ptr::null_mut(),
                    lock: ptr::null_mut(),
                    unlock: ptr::null_mut(),
                    flush_locked_buffer: ptr::null_mut(),
                    reread_locked_buffer: ptr::null_mut(),
                    get_metadata: ptr::null_mut(),
                    get_standard_metadata: Some(mock_get_std),
                    set_metadata: ptr::null_mut(),
                    set_standard_metadata: ptr::null_mut(),
                    list_supported_metadata_types: ptr::null_mut(),
                    dump_buffer: ptr::null_mut(),
                    dump_all_buffers: ptr::null_mut(),
                    get_reserved_region: ptr::null_mut(),
                },
            });
            let mapper_ptr: *mut AIMapper = &mut *mapper;
            let mut native_storage = vec![12i32, fds.len() as i32, 0i32];
            native_storage.extend_from_slice(fds);
            native_storage.resize(native_storage.len() + 4, 0);
            let gr = AimMapperGralloc {
                base: UGralloc {
                    ops: UGrallocOps {
                        get_buffer_basic_info: Some(aimapper_get_buffer_basic_info),
                        get_buffer_color_info: Some(aimapper_get_buffer_color_info),
                        get_front_rendering_usage: None,
                        destroy: None,
                    },
                    kind: 0,
                },
                mapper_lib: ptr::null_mut(),
                mapper: mapper_ptr,
            };
            Self { mapper, mock, gr, native_storage }
        }

        fn run_basic(&self, hal_format: c_int, pre_out: &UGrallocBufferBasicInfo) -> (c_int, UGrallocBufferBasicInfo) {
            unsafe {
                MOCK_PTR.with(|m| m.set(&self.mock as *const MockMapper));
                let handle = self.native_storage.as_ptr() as *const NativeHandle;
                let mut hnd = UGrallocBufferHandle { handle, hal_format, pixel_stride: 0 };
                let mut out = *pre_out;
                let rc = (self.gr.base.ops.get_buffer_basic_info.unwrap())(
                    &self.gr.base as *const UGralloc as *mut UGralloc,
                    &mut hnd,
                    &mut out,
                );
                MOCK_PTR.with(|m| m.set(ptr::null()));
                (rc, out)
            }
        }

        fn run_color(&self) -> (c_int, UGrallocBufferColorInfo) {
            unsafe {
                MOCK_PTR.with(|m| m.set(&self.mock as *const MockMapper));
                let handle = self.native_storage.as_ptr() as *const NativeHandle;
                let mut hnd = UGrallocBufferHandle { handle, hal_format: 0, pixel_stride: 0 };
                let mut out = UGrallocBufferColorInfo {
                    yuv_color_space: -9,
                    sample_range: -9,
                    horizontal_siting: -9,
                    vertical_siting: -9,
                };
                let rc = (self.gr.base.ops.get_buffer_color_info.unwrap())(
                    &self.gr.base as *const UGralloc as *mut UGralloc,
                    &mut hnd,
                    &mut out,
                );
                MOCK_PTR.with(|m| m.set(ptr::null()));
                (rc, out)
            }
        }
    }

    fn zero_basic() -> UGrallocBufferBasicInfo {
        UGrallocBufferBasicInfo {
            drm_fourcc: 0,
            modifier: 0,
            num_planes: 0,
            fds: [0; 4],
            offsets: [0; 4],
            strides: [0; 4],
            alloc_size: 0,
            layer_count: 0,
        }
    }

    fn basic_mock() -> MockMapper {
        MockMapper {
            fourcc: Some(0x34325241), // ABGR8888-ish arbitrary non-zero fourcc
            modifier: Some(0x0500000000000042),
            planes: Some(planes_payload(&[(0, 4096)])),
            compression: Some(extendable(
                SMT_COMPRESSION,
                COMPRESSION_STD_NAME,
                0,
            )),
            layer_count: Some(1),
            alloc_size: Some(16384),
            dataspace: None,
            chroma_siting: None,
        }
    }

    #[test]
    fn md_reader_handles_unaligned_and_truncation() {
        unsafe {
            let mut backing = vec![0xAAu8];
            backing.extend_from_slice(&frame(99, &7i64.to_ne_bytes()));
            let p = backing.as_ptr().add(1);
            let mut r = MdReader { p, end: p.add(backing.len() - 1), ok: true };
            assert!(r.header(99));
            assert_eq!(r.md_i64(), 7);
            assert!(r.ok);

            let mut r2 = MdReader { p, end: p.add(10), ok: true };
            assert!(!r2.header(99));
            assert!(!r2.ok);

            let mut neg = Vec::new();
            neg.extend_from_slice(&(-5i64).to_ne_bytes());
            let mut rn = MdReader { p: neg.as_ptr(), end: neg.as_ptr().add(neg.len()), ok: true };
            let mut out = [1 as c_char; 8];
            rn.take_str(out.as_mut_ptr(), out.len());
            assert!(!rn.ok);
            assert_eq!(out[0], 0);
        }
    }

    #[test]
    fn basic_info_single_plane_linear_and_fds() {
        unsafe {
            // numFds = 1, num_planes = 1 -> shared fd
            let rig = TestRig::new(basic_mock(), &[42]);
            let (rc, out) = rig.run_basic(0, &zero_basic());
            assert_eq!(rc, 0);
            assert_eq!(out.drm_fourcc, 0x34325241);
            assert_eq!(out.modifier, 0x0500000000000042);
            assert_eq!(out.num_planes, 1);
            assert_eq!(out.fds[0], 42);
            assert_eq!(out.offsets, [0, 0, 0, 0]);
            assert_eq!(out.strides, [4096, 0, 0, 0]);
            assert_eq!(out.layer_count, 1);
            assert_eq!(out.alloc_size, 16384);

            // numFds = 1 with 2 planes (not UBWC layout) -> share data[0]
            let mut m = basic_mock();
            m.planes = Some(planes_payload(&[(0, 4096), (8192, 4096)]));
            let rig2 = TestRig::new(m, &[7]);
            let (rc2, out2) = rig2.run_basic(0, &zero_basic());
            assert_eq!(rc2, 0);
            assert_eq!(out2.num_planes, 2);
            assert_eq!(out2.fds[0], 7);
            assert_eq!(out2.fds[1], 7);
            assert_eq!(out2.offsets[1], 8192);

            // numFds = 2 with 2 planes -> distinct fds
            let mut m3 = basic_mock();
            m3.planes = Some(planes_payload(&[(0, 4096), (8192, 4096)]));
            m3.compression = None; // no compression metadata -> fall back to layout sig (not UBWC since off[1]>0)
            let rig3 = TestRig::new(m3, &[7, 9]);
            let (rc3, out3) = rig3.run_basic(0, &zero_basic());
            assert_eq!(rc3, 0);
            assert_eq!(out3.fds[0], 7);
            assert_eq!(out3.fds[1], 9);

            // numFds == 0 -> -EINVAL
            let rig0 = TestRig::new(basic_mock(), &[]);
            let (rc0, _) = rig0.run_basic(0, &zero_basic());
            assert_eq!(rc0, -EINVAL);
        }
    }

    #[test]
    fn basic_info_fourcc_and_modifier_fallbacks() {
        unsafe {
            // fourcc == 0 and HAL lookup returns none -> -EINVAL
            let mut m = basic_mock();
            m.fourcc = Some(0);
            TEST_HAL_FOURCC.with(|c| *c.borrow_mut() = None);
            let rig = TestRig::new(m, &[3]);
            let (rc, _) = rig.run_basic(1234, &zero_basic());
            assert_eq!(rc, -EINVAL);

            // fourcc == 0 and HAL lookup succeeds -> derived fourcc used
            TEST_HAL_FOURCC.with(|c| *c.borrow_mut() = Some(0x12345678));
            let mut m2 = basic_mock();
            m2.fourcc = Some(0);
            let rig2 = TestRig::new(m2, &[3]);
            let (rc2, out2) = rig2.run_basic(34, &zero_basic());
            assert_eq!(rc2, 0);
            assert_eq!(out2.drm_fourcc, 0x12345678);
            TEST_HAL_FOURCC.with(|c| *c.borrow_mut() = None);

            // modifier unavailable -> DRM_FORMAT_MOD_INVALID
            let mut m3 = basic_mock();
            m3.modifier = None;
            let rig3 = TestRig::new(m3, &[3]);
            let (rc3, out3) = rig3.run_basic(0, &zero_basic());
            assert_eq!(rc3, 0);
            assert_eq!(out3.modifier, DRM_FORMAT_MOD_INVALID);

            // planes need <= 0 -> -EINVAL (after modifier set in out, C semantics)
            let mut m4 = basic_mock();
            m4.planes = None;
            let rig4 = TestRig::new(m4, &[3]);
            let (rc4, out4) = rig4.run_basic(0, &zero_basic());
            assert_eq!(rc4, -EINVAL);
            assert_eq!(out4.drm_fourcc, m4_fourcc_check(), "fourcc already written before plane check");
        }
    }

    fn m4_fourcc_check() -> u32 { 0x34325241 }

    #[test]
    fn basic_info_ubwc_collapse_both_triggers() {
        unsafe {
            // 1) Layout signature trigger: 2 planes, off[1]==0, off[0]>0, stride[1]<stride[0], no metadata
            let mut m = basic_mock();
            m.modifier = Some(0); // mapper lies LINEAR
            m.compression = None;
            m.planes = Some(planes_payload(&[(86016, 4864), (0, 128)]));
            let rig = TestRig::new(m, &[11, 22]);
            let (rc, out) = rig.run_basic(0, &zero_basic());
            assert_eq!(rc, 0);
            assert_eq!(out.num_planes, 1);
            assert_eq!(out.modifier, DRM_FORMAT_MOD_QCOM_COMPRESSED);
            assert_eq!(out.offsets, [0, 0, 0, 0]);
            assert_eq!(out.strides[0], 4864);
            assert_eq!(out.strides[1], 0);
            assert_eq!(out.fds[0], 11); // single fd copied for collapsed plane

            // 2) COMPRESSION metadata trigger: value != 0 on 1 plane
            let mut m2 = basic_mock();
            m2.compression = Some(extendable(SMT_COMPRESSION, COMPRESSION_STD_NAME, 1));
            m2.planes = Some(planes_payload(&[(4096, 4864)]));
            let rig2 = TestRig::new(m2, &[33]);
            let (rc2, out2) = rig2.run_basic(0, &zero_basic());
            assert_eq!(rc2, 0);
            assert_eq!(out2.num_planes, 1);
            assert_eq!(out2.modifier, DRM_FORMAT_MOD_QCOM_COMPRESSED);
            assert_eq!(out2.offsets[0], 0);
            assert_eq!(out2.strides[0], 4864);

            // 3) Vendor compression name (non-standard name) also means compressed
            let mut m3 = basic_mock();
            m3.compression = Some(extendable(SMT_COMPRESSION, b"com.qti.ubwc", 1));
            let rig3 = TestRig::new(m3, &[1]);
            let (_, out3) = rig3.run_basic(0, &zero_basic());
            assert_eq!(out3.modifier, DRM_FORMAT_MOD_QCOM_COMPRESSED);

            // 4) Standard name + value 0 and non-UBWC 2-plane layout -> NOT collapsed
            let mut m4 = basic_mock();
            m4.planes = Some(planes_payload(&[(0, 4096), (8192, 2048)]));
            let rig4 = TestRig::new(m4, &[1, 2]);
            let (_, out4) = rig4.run_basic(0, &zero_basic());
            assert_eq!(out4.num_planes, 2);
            assert_ne!(out4.modifier, DRM_FORMAT_MOD_QCOM_COMPRESSED);
        }
    }

    #[test]
    fn basic_info_plane_errors_and_layer_alloc_optional() {
        unsafe {
            // 0 planes -> implausible -> -EINVAL
            let mut m = basic_mock();
            m.planes = Some(planes_payload(&[]));
            let rig = TestRig::new(m, &[1]);
            assert_eq!(rig.run_basic(0, &zero_basic()).0, -EINVAL);

            // 5 planes -> implausible -> -EINVAL
            let mut m2 = basic_mock();
            m2.planes = Some(planes_payload(&[(0, 1), (1, 1), (2, 1), (3, 1), (4, 1)]));
            let rig2 = TestRig::new(m2, &[1]);
            assert_eq!(rig2.run_basic(0, &zero_basic()).0, -EINVAL);

            // layer_count / alloc_size absent -> left at existing (zero) values
            let mut m3 = basic_mock();
            m3.layer_count = None;
            m3.alloc_size = None;
            let rig3 = TestRig::new(m3, &[1]);
            let (rc3, out3) = rig3.run_basic(0, &zero_basic());
            assert_eq!(rc3, 0);
            assert_eq!(out3.layer_count, 0);
            assert_eq!(out3.alloc_size, 0);
        }
    }

    #[test]
    fn color_info_dataspace_and_siting_mapping() {
        unsafe {
            // Null handle: returns -EINVAL, leaves defaults untouched.
            let rig = TestRig::new(basic_mock(), &[1]);
            let mut hnd = UGrallocBufferHandle { handle: ptr::null(), hal_format: 0, pixel_stride: 0 };
            let mut out = UGrallocBufferColorInfo {
                yuv_color_space: 777,
                sample_range: 0,
                horizontal_siting: 0,
                vertical_siting: 0,
            };
            let rc = aimapper_get_buffer_color_info(
                &rig.gr.base as *const UGralloc as *mut UGralloc,
                &mut hnd,
                &mut out,
            );
            assert_eq!(rc, -EINVAL);
            assert_eq!(out.yuv_color_space, 777);

            // Defaults (no dataspace, no siting)
            let (rc_d, out_d) = rig.run_color();
            assert_eq!(rc_d, 0);
            assert_eq!(out_d.yuv_color_space, DRI_YUV_COLOR_SPACE_ITU_REC601);
            assert_eq!(out_d.sample_range, DRI_YUV_NARROW_RANGE);
            assert_eq!(out_d.horizontal_siting, DRI_YUV_CHROMA_SITING_0_5);
            assert_eq!(out_d.vertical_siting, DRI_YUV_CHROMA_SITING_0_5);

            // BT2020_CL + full range + cosited horizontal
            let mut m = basic_mock();
            m.dataspace = Some(DS_STANDARD_BT2020_CL | DS_RANGE_FULL);
            m.chroma_siting = Some(extendable(SMT_CHROMA_SITING, b"ChromaSiting", CHROMA_SITING_COSITED_HORIZONTAL));
            let (rc1, out1) = TestRig::new(m, &[1]).run_color();
            assert_eq!(rc1, 0);
            assert_eq!(out1.yuv_color_space, DRI_YUV_COLOR_SPACE_ITU_REC2020);
            assert_eq!(out1.sample_range, DRI_YUV_FULL_RANGE);
            assert_eq!(out1.horizontal_siting, DRI_YUV_CHROMA_SITING_0);
            assert_eq!(out1.vertical_siting, DRI_YUV_CHROMA_SITING_0_5);

            // Vertical only
            let mut m2 = basic_mock();
            m2.chroma_siting = Some(extendable(SMT_CHROMA_SITING, b"ChromaSiting", CHROMA_SITING_COSITED_VERTICAL));
            let (_, out2) = TestRig::new(m2, &[1]).run_color();
            assert_eq!(out2.horizontal_siting, DRI_YUV_CHROMA_SITING_0_5);
            assert_eq!(out2.vertical_siting, DRI_YUV_CHROMA_SITING_0);
        }
    }

    #[test]
    fn create_from_mapper_checks_and_full_lifecycle() {
        unsafe {
            let mut m_old = AIMapper {
                version: 4,
                v5: basic_test_v5(),
            };
            assert!(create_from_mapper(ptr::null_mut(), &mut m_old).is_null());

            let mut m_v5_no_fn = m_old;
            m_v5_no_fn.version = 5;
            m_v5_no_fn.v5.get_standard_metadata = None;
            assert!(create_from_mapper(ptr::null_mut(), &mut m_v5_no_fn).is_null());

            assert!(create_from_mapper(ptr::null_mut(), ptr::null_mut()).is_null());

            // Valid v5 mapper -> heap object with exact vtable, destroy() frees it.
            let mut mapper = AIMapper { version: 5, v5: basic_test_v5() };
            let lib_sentinel = 0x1234usize as *mut c_void;
            let base_ptr = create_from_mapper(lib_sentinel, &mut mapper);
            assert!(!base_ptr.is_null());

            let gr = base_ptr as *mut AimMapperGralloc;
            assert_eq!((*gr).mapper_lib, lib_sentinel);
            assert_eq!((*gr).mapper, &mut mapper as *mut AIMapper);
            assert_eq!((*base_ptr).kind, 0); // calloc zeroes `type`; u_gralloc.c sets it later
            assert!((*base_ptr).ops.get_buffer_basic_info.is_some());
            assert!((*base_ptr).ops.get_buffer_color_info.is_some());
            assert_eq!(destroy_gralloc(base_ptr), 0);
        }
    }

    fn basic_test_v5() -> AIMapperV5 {
        AIMapperV5 {
            import_buffer: ptr::null_mut(),
            free_buffer: ptr::null_mut(),
            get_transport_size: ptr::null_mut(),
            lock: ptr::null_mut(),
            unlock: ptr::null_mut(),
            flush_locked_buffer: ptr::null_mut(),
            reread_locked_buffer: ptr::null_mut(),
            get_metadata: ptr::null_mut(),
            get_standard_metadata: Some(mock_get_std),
            set_metadata: ptr::null_mut(),
            set_standard_metadata: ptr::null_mut(),
            list_supported_metadata_types: ptr::null_mut(),
            dump_buffer: ptr::null_mut(),
            dump_all_buffers: ptr::null_mut(),
            get_reserved_region: ptr::null_mut(),
        }
    }
}

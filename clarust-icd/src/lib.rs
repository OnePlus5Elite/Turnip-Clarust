use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

type VkResult = i32;
type VkInstance = *mut c_void;
type PfnVkVoidFunction = Option<unsafe extern "system" fn()>;

const RTLD_NOW: c_int = 2;
const VK_SUCCESS: VkResult = 0;
const VK_ERROR_INITIALIZATION_FAILED: VkResult = -3;

extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dladdr(addr: *const c_void, info: *mut DlInfo) -> c_int;
}

#[repr(C)]
struct DlInfo {
    dli_fname: *const c_char,
    dli_fbase: *mut c_void,
    dli_sname: *const c_char,
    dli_saddr: *mut c_void,
}

static REAL: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

unsafe fn cstr_len(s: *const c_char) -> usize {
    let mut n = 0usize;
    while *s.add(n) != 0 {
        n += 1;
    }
    n
}

unsafe fn try_dlopen(name: *const c_char) -> *mut c_void {
    dlopen(name, RTLD_NOW)
}

unsafe fn load_from_self_dir(buf: &mut [u8; 512]) -> *mut c_void {
    let mut info: DlInfo = core::mem::zeroed();
    let self_fn: *const c_void = vk_icdGetInstanceProcAddr as *const c_void;
    if dladdr(self_fn, &mut info) == 0 || info.dli_fname.is_null() {
        return ptr::null_mut();
    }
    let fname = info.dli_fname;
    let len = cstr_len(fname);
    if len == 0 || len + 32 >= buf.len() {
        return ptr::null_mut();
    }
    let mut slash: isize = -1;
    let mut i: usize = 0;
    while i < len {
        buf[i] = *fname.add(i) as u8;
        if buf[i] == b'/' {
            slash = i as isize;
        }
        i += 1;
    }
    let dir_end = if slash >= 0 { (slash as usize) + 1 } else { 0usize };
    let soname = b"libvulkan_freedreno.so\0";
    let mut j = 0usize;
    while soname[j] != 0 {
        if dir_end + j >= buf.len() - 1 {
            return ptr::null_mut();
        }
        buf[dir_end + j] = soname[j];
        j += 1;
    }
    buf[dir_end + j] = 0;
    try_dlopen(buf.as_ptr() as *const c_char)
}

unsafe fn ensure_loaded() -> *mut c_void {
    let h = REAL.load(Ordering::Relaxed);
    if !h.is_null() {
        return h;
    }
    let mut buf = [0u8; 512];
    let mut handle = load_from_self_dir(&mut buf);
    if handle.is_null() {
        handle = try_dlopen(b"libvulkan_freedreno.so\0".as_ptr() as *const c_char);
    }
    if handle.is_null() {
        handle = try_dlopen(b"vulkan.freedreno.so\0".as_ptr() as *const c_char);
    }
    if !handle.is_null() {
        REAL.store(handle, Ordering::Relaxed);
    }
    handle
}

unsafe fn real_sym(name: *const u8) -> *mut c_void {
    let h = ensure_loaded();
    if h.is_null() {
        return ptr::null_mut();
    }
    dlsym(h, name as *const c_char)
}

#[no_mangle]
pub unsafe extern "system" fn vk_icdGetInstanceProcAddr(
    instance: VkInstance,
    name: *const c_char,
) -> PfnVkVoidFunction {
    let p = real_sym(b"vk_icdGetInstanceProcAddr\0".as_ptr());
    if p.is_null() {
        return None;
    }
    let f: unsafe extern "system" fn(VkInstance, *const c_char) -> PfnVkVoidFunction =
        core::mem::transmute(p);
    f(instance, name)
}

#[no_mangle]
pub unsafe extern "system" fn vk_icdNegotiateLoaderICDInterfaceVersion(
    supported_version: *mut u32,
) -> VkResult {
    let p = real_sym(b"vk_icdNegotiateLoaderICDInterfaceVersion\0".as_ptr());
    if p.is_null() {
        if !supported_version.is_null() {
            *supported_version = 1;
        }
        return VK_SUCCESS;
    }
    let f: unsafe extern "system" fn(*mut u32) -> VkResult = core::mem::transmute(p);
    f(supported_version)
}

#[no_mangle]
pub unsafe extern "system" fn vkGetInstanceProcAddr(
    instance: VkInstance,
    name: *const c_char,
) -> PfnVkVoidFunction {
    let p = real_sym(b"vkGetInstanceProcAddr\0".as_ptr());
    if p.is_null() {
        return vk_icdGetInstanceProcAddr(instance, name);
    }
    let f: unsafe extern "system" fn(VkInstance, *const c_char) -> PfnVkVoidFunction =
        core::mem::transmute(p);
    f(instance, name)
}

#[no_mangle]
pub unsafe extern "system" fn vk_icdGetPhysicalDeviceProcAddr(
    instance: VkInstance,
    name: *const c_char,
) -> PfnVkVoidFunction {
    let p = real_sym(b"vk_icdGetPhysicalDeviceProcAddr\0".as_ptr());
    if p.is_null() {
        return vk_icdGetInstanceProcAddr(instance, name);
    }
    let f: unsafe extern "system" fn(VkInstance, *const c_char) -> PfnVkVoidFunction =
        core::mem::transmute(p);
    f(instance, name)
}

#[no_mangle]
pub unsafe extern "system" fn vkEnumerateInstanceExtensionProperties(
    layer_name: *const c_char,
    property_count: *mut u32,
    properties: *mut c_void,
) -> VkResult {
    let p = real_sym(b"vkEnumerateInstanceExtensionProperties\0".as_ptr());
    if p.is_null() {
        return VK_ERROR_INITIALIZATION_FAILED;
    }
    let f: unsafe extern "system" fn(*const c_char, *mut u32, *mut c_void) -> VkResult =
        core::mem::transmute(p);
    f(layer_name, property_count, properties)
}

#[no_mangle]
pub unsafe extern "system" fn vkEnumerateInstanceLayerProperties(
    property_count: *mut u32,
    properties: *mut c_void,
) -> VkResult {
    let p = real_sym(b"vkEnumerateInstanceLayerProperties\0".as_ptr());
    if p.is_null() {
        if !property_count.is_null() {
            *property_count = 0;
        }
        return VK_SUCCESS;
    }
    let f: unsafe extern "system" fn(*mut u32, *mut c_void) -> VkResult =
        core::mem::transmute(p);
    f(property_count, properties)
}

#[no_mangle]
pub unsafe extern "system" fn vkCreateInstance(
    create_info: *const c_void,
    allocator: *const c_void,
    instance: *mut VkInstance,
) -> VkResult {
    let p = real_sym(b"vkCreateInstance\0".as_ptr());
    if p.is_null() {
        return VK_ERROR_INITIALIZATION_FAILED;
    }
    let f: unsafe extern "system" fn(*const c_void, *const c_void, *mut VkInstance) -> VkResult =
        core::mem::transmute(p);
    f(create_info, allocator, instance)
}

#[no_mangle]
pub unsafe extern "system" fn vkEnumerateInstanceVersion(api_version: *mut u32) -> VkResult {
    let p = real_sym(b"vkEnumerateInstanceVersion\0".as_ptr());
    if p.is_null() {
        if !api_version.is_null() {
            *api_version = 1 << 22;
        }
        return VK_SUCCESS;
    }
    let f: unsafe extern "system" fn(*mut u32) -> VkResult = core::mem::transmute(p);
    f(api_version)
}

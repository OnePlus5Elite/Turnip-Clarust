#![no_std]
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code)]

mod table;
use table::{FORMATS, FORMATS_COUNT};

use core::ffi::{c_char, c_int, c_void};
use core::ptr;

#[no_mangle]
pub static RUST_FDL_MARKER: [u8; 18] = *b"clarust-fdl-rs-v1\0";

// ---- Constants (from Mesa/freedreno headers, verified by dump_all.txt) ----
const PIPE_FORMAT_NONE: u32 = 0;
const PIPE_FORMAT_R8_UINT: u32 = 73;
const PIPE_FORMAT_Y8_UNORM: u32 = 136;
const PIPE_FORMAT_A1R5G5B5_UNORM: u32 = 299;
const PIPE_FORMAT_A1B5G5R5_UNORM: u32 = 301;
const PIPE_FORMAT_X24S8_UINT: u32 = 275;
const PIPE_FORMAT_R9G9B9E5_FLOAT: u32 = 367;
const PIPE_FORMAT_Z16_UNORM: u32 = 269;
const PIPE_FORMAT_Z24X8_UNORM: u32 = 277;
const PIPE_FORMAT_Z24_UNORM_S8_UINT: u32 = 273;
const PIPE_FORMAT_X8Z24_UNORM: u32 = 278;
const PIPE_FORMAT_S8_UINT_Z24_UNORM: u32 = 274;
const PIPE_FORMAT_Z32_FLOAT: u32 = 272;
const PIPE_FORMAT_Z32_FLOAT_S8X24_UINT: u32 = 280;
const PIPE_FORMAT_COUNT: u32 = 481;

const TILE6_LINEAR: u32 = 0;
const FMT6_NONE: u32 = 255;
const FMT6_1_5_5_5_UNORM: u32 = 12;
const FMT6_8_UNORM: u32 = 3;

const DEPTH6_16: u32 = 1;
const DEPTH6_24_8: u32 = 2;
const DEPTH6_32: u32 = 4;

const WZYX: u32 = 0;
const WXYZ: u32 = 1;
const ZYXW: u32 = 2;

const FDL_MAX_MIP_LEVELS: usize = 15;
const RGB_TILE_WIDTH_ALIGNMENT: u32 = 64;
const RGB_TILE_HEIGHT_ALIGNMENT: u32 = 16;
const UBWC_PLANE_SIZE_ALIGNMENT: u32 = 4096;
const FDL_LINEAR_FALLBACK_THRESHOLD: u32 = 16;

// util_format_layout
const UTIL_FORMAT_LAYOUT_ASTC: u32 = 6;
const UTIL_FORMAT_LAYOUT_PLANAR2: u32 = 8;
const UTIL_FORMAT_LAYOUT_PLANAR3: u32 = 9;

// ---- Struct offsets/sizes (verified by dump_all.txt) ----
const SIZEOF_FDL_SLICE: usize = 8; // offset(4) + size0(4)
const SIZEOF_FDL_LAYOUT: usize = 328;
const OFF_P_FORMAT: usize = 0;
const OFF_P_NR_SAMPLES: usize = 4;
const OFF_P_WIDTH0: usize = 8;
const OFF_P_HEIGHT0: usize = 12;
const OFF_P_DEPTH0: usize = 16;
const OFF_P_MIP_LEVELS: usize = 20;
const OFF_P_ARRAY_SIZE: usize = 24;
const OFF_P_TILE_MODE: usize = 28;
const OFF_P_UBWC: usize = 32;
const OFF_P_FORCE_UBWC: usize = 33;
const OFF_P_IS_3D: usize = 34;
const OFF_P_IS_MUTABLE: usize = 35;
const OFF_P_SPARSE: usize = 36;
const OFF_P_FORCE_DISABLE_LINEAR_FALLBACK: usize = 37;
const OFF_P_PLANE: usize = 40;

const OFF_L_SLICES: usize = 0;
const OFF_L_UBWC_SLICES: usize = 120;
const OFF_L_PITCH0: usize = 240;
const OFF_L_UBWC_WIDTH0: usize = 244;
const OFF_L_LAYER_SIZE: usize = 248;
const OFF_L_UBWC_LAYER_SIZE: usize = 256;
const OFF_L_FLAGS: usize = 264; // ubwc:1 layer_first:1 tile_all:1 is_mutable:1 tile_mode:2
const OFF_L_CPP: usize = 265;
const OFF_L_CPP_SHIFT: usize = 266;
const OFF_L_LINEAR_FALLBACK_THRESHOLD_TEXELS: usize = 268;
const OFF_L_WIDTH0: usize = 272;
const OFF_L_HEIGHT0: usize = 276;
const OFF_L_DEPTH0: usize = 280;
const OFF_L_MIP_LEVELS: usize = 284;
const OFF_L_NR_SAMPLES: usize = 288;
const OFF_L_MIP_TAIL_FIRST_LOD: usize = 292;
const OFF_L_FORMAT: usize = 296;
const OFF_L_SIZE: usize = 304;
const OFF_L_BASE_ALIGN: usize = 312;
const OFF_L_PITCHALIGN: usize = 316;
const OFF_L_PLANE: usize = 320;

const OFF_E_OFFSET: usize = 0;
const OFF_E_PITCH: usize = 4;

// fd_dev_info
const OFF_DEV_HAS_ASTC_HDR: usize = 703;
const OFF_DEV_HAS_UBWC_LINEAR_MIPMAP_FALLBACK: usize = 712;
const OFF_DEV_SUPPORTS_LINEAR_MIPMAP_THRESHOLD_IN_BLOCKS: usize = 713;
const OFF_DEV_IS_A702: usize = 717;

// util_format_description
const OFF_DESC_BLOCK_WIDTH: usize = 24;
const OFF_DESC_BLOCK_HEIGHT: usize = 28;
const OFF_DESC_BLOCK_BITS: usize = 36;
const OFF_DESC_LAYOUT: usize = 40;
const OFF_DESC_COLORSPACE: usize = 68;
const OFF_DESC_NAME: usize = 8; // const char *name

// ---- Raw read/write helpers (unaligned, no panics) ----
#[inline(always)]
unsafe fn ru8(p: *const u8, off: usize) -> u8 { ptr::read_unaligned(p.add(off)) }
#[inline(always)]
unsafe fn ru32(p: *const u8, off: usize) -> u32 { ptr::read_unaligned(p.add(off) as *const u32) }
#[inline(always)]
unsafe fn ru64(p: *const u8, off: usize) -> u64 { ptr::read_unaligned(p.add(off) as *const u64) }
#[inline(always)]
unsafe fn wu8(p: *mut u8, off: usize, v: u8) { ptr::write_unaligned(p.add(off), v) }
#[inline(always)]
unsafe fn wu32(p: *mut u8, off: usize, v: u32) { ptr::write_unaligned(p.add(off) as *mut u32, v) }
#[inline(always)]
unsafe fn wu64(p: *mut u8, off: usize, v: u64) { ptr::write_unaligned(p.add(off) as *mut u64, v) }
#[inline(always)]
unsafe fn rbool(p: *const u8, off: usize) -> bool { ru8(p, off) != 0 }

#[inline(always)]
fn align(v: u32, a: u32) -> u32 {
    if a == 0 { return v; }
    let mask = a.wrapping_sub(1);
    v.wrapping_add(mask) & !mask
}
#[inline(always)]
fn align64(v: u64, a: u64) -> u64 {
    if a == 0 { return v; }
    let mask = a.wrapping_sub(1);
    v.wrapping_add(mask) & !mask
}
#[inline(always)]
fn u_minify(v: u32, level: u32) -> u32 {
    let x = if level > 31 { 31 } else { level };
    let s = v >> x;
    if s > 1 { s } else { 1 }
}
#[inline(always)]
fn util_next_power_of_two(v: u32) -> u32 {
    if v <= 1 { return 1; }
    // 32 - leading_zeros(v-1)
    let m = v - 1;
    let shift = 32u32.wrapping_sub(m.leading_zeros());
    if shift >= 32 { 0 } else { 1u32 << shift }
}
#[inline(always)]
fn util_is_power_of_two_or_zero(v: u32) -> bool {
    (v & v.wrapping_sub(1)) == 0
}
#[inline(always)]
fn ffs_u32(v: u32) -> u32 {
    if v == 0 { 0 } else { v.trailing_zeros() + 1 }
}

// ---- externs from Mesa/util ----
extern "C" {
    fn util_format_description(format: u32) -> *const u8; // struct util_format_description*
    fn fprintf(stream: *mut c_void, fmt: *const c_char, ...) -> c_int;
    static mut stderr: *mut c_void;
}

// ---- Minimal util_format_* helpers (matching Mesa semantics) ----
#[inline(always)]
unsafe fn desc_ptr(format: u32) -> *const u8 {
    util_format_description(format)
}
#[inline(always)]
unsafe fn fmt_block_width(desc: *const u8) -> u32 { ru32(desc, OFF_DESC_BLOCK_WIDTH) }
#[inline(always)]
unsafe fn fmt_block_height(desc: *const u8) -> u32 { ru32(desc, OFF_DESC_BLOCK_HEIGHT) }
#[inline(always)]
unsafe fn fmt_block_bits(desc: *const u8) -> u32 { ru32(desc, OFF_DESC_BLOCK_BITS) }
#[inline(always)]
unsafe fn fmt_layout(desc: *const u8) -> u32 { ru32(desc, OFF_DESC_LAYOUT) }
#[inline(always)]
unsafe fn fmt_colorspace(desc: *const u8) -> u32 { ru32(desc, OFF_DESC_COLORSPACE) } // enum util_format_colorspace (u32)
#[inline(always)]
unsafe fn fmt_is_astc(desc: *const u8) -> bool { fmt_layout(desc) == UTIL_FORMAT_LAYOUT_ASTC }
#[inline(always)]
unsafe fn util_format_name_rs(format: u32) -> *const c_char {
    let desc = desc_ptr(format);
    if desc.is_null() { return b"PIPE_FORMAT_???\0".as_ptr() as *const c_char; }
    let n = ptr::read_unaligned(desc.add(OFF_DESC_NAME) as *const *const c_char);
    if n.is_null() { b"PIPE_FORMAT_???\0".as_ptr() as *const c_char } else { n }
}

#[inline(always)]
unsafe fn util_format_get_blocksize(format: u32) -> u32 {
    let d = desc_ptr(format);
    if d.is_null() { return 0; }
    let bits = fmt_block_bits(d);
    let bytes = bits / 8;
    if bytes == 0 { 1 } else { bytes }
}
#[inline(always)]
unsafe fn util_format_get_blockwidth(format: u32) -> u32 {
    let d = desc_ptr(format);
    if d.is_null() { return 1; }
    fmt_block_width(d)
}
#[inline(always)]
unsafe fn util_format_get_blockheight(format: u32) -> u32 {
    let d = desc_ptr(format);
    if d.is_null() { return 1; }
    fmt_block_height(d)
}
#[inline(always)]
unsafe fn util_format_get_nblocksx(format: u32, width: u32) -> u32 {
    let bw = util_format_get_blockwidth(format);
    if bw == 0 { return 0; }
    // (width + bw - 1) / bw but careful about overflow
    width.wrapping_add(bw.wrapping_sub(1)) / bw
}
#[inline(always)]
unsafe fn util_format_get_nblocksy(format: u32, height: u32) -> u32 {
    let bh = util_format_get_blockheight(format);
    if bh == 0 { return 0; }
    height.wrapping_add(bh.wrapping_sub(1)) / bh
}

#[inline(always)]
unsafe fn util_format_get_num_planes(format: u32) -> u32 {
    let d = desc_ptr(format);
    if d.is_null() { return 1; }
    match fmt_layout(d) {
        UTIL_FORMAT_LAYOUT_PLANAR3 => 3,
        UTIL_FORMAT_LAYOUT_PLANAR2 => 2,
        _ => 1,
    }
}

unsafe fn util_format_get_nr_components(format: u32) -> u32 {
    let d = desc_ptr(format);
    if d.is_null() { return 0; }
    // nr_channels is a 3-bit bitfield inside u32 at offset 44
    ru32(d, 44) & 7
}

unsafe fn util_format_is_depth_or_stencil(format: u32) -> bool {
    let d = desc_ptr(format);
    if d.is_null() { return false; }
    let cs = fmt_colorspace(d);
    if cs != 3 { // UTIL_FORMAT_COLORSPACE_ZS
        return false;
    }
    let sw = d.add(64); // swizzle[0..4] u8 array at offset 64
    const SWIZ_NONE: u8 = 6; // PIPE_SWIZZLE_NONE
    ru8(sw, 0) != SWIZ_NONE || ru8(sw, 1) != SWIZ_NONE
}

const PIPE_FORMAT_ASTC_4x4_FLOAT: u32 = 225;
const PIPE_FORMAT_ASTC_5x4_FLOAT: u32 = 226;
const PIPE_FORMAT_ASTC_5x5_FLOAT: u32 = 227;
const PIPE_FORMAT_ASTC_6x5_FLOAT: u32 = 228;
const PIPE_FORMAT_ASTC_6x6_FLOAT: u32 = 229;
const PIPE_FORMAT_ASTC_8x5_FLOAT: u32 = 230;
const PIPE_FORMAT_ASTC_8x6_FLOAT: u32 = 231;
const PIPE_FORMAT_ASTC_8x8_FLOAT: u32 = 232;
const PIPE_FORMAT_ASTC_10x5_FLOAT: u32 = 233;
const PIPE_FORMAT_ASTC_10x6_FLOAT: u32 = 234;
const PIPE_FORMAT_ASTC_10x8_FLOAT: u32 = 235;
const PIPE_FORMAT_ASTC_10x10_FLOAT: u32 = 236;
const PIPE_FORMAT_ASTC_12x10_FLOAT: u32 = 237;
const PIPE_FORMAT_ASTC_12x12_FLOAT: u32 = 238;
const PIPE_FORMAT_BPTC_RGBA_UNORM: u32 = 197;
const PIPE_FORMAT_BPTC_SRGBA: u32 = 200;
const PIPE_FORMAT_BPTC_RGB_FLOAT: u32 = 198;
const PIPE_FORMAT_BPTC_RGB_UFLOAT: u32 = 199;

// ---- fd6_format_table.c functions (9) ----

#[no_mangle]
pub unsafe extern "C" fn fd6_pipe2depth(format: u32) -> u32 {
    match format {
        PIPE_FORMAT_Z16_UNORM => DEPTH6_16,
        PIPE_FORMAT_Z24X8_UNORM
        | PIPE_FORMAT_Z24_UNORM_S8_UINT
        | PIPE_FORMAT_X8Z24_UNORM
        | PIPE_FORMAT_S8_UINT_Z24_UNORM => DEPTH6_24_8,
        PIPE_FORMAT_Z32_FLOAT | PIPE_FORMAT_Z32_FLOAT_S8X24_UINT => DEPTH6_32,
        _ => !0u32,
    }
}

#[inline(always)]
fn formats_row(format: u32) -> Option<&'static table::Fd6Format> {
    if (format as usize) < FORMATS_COUNT {
        FORMATS.get(format as usize)
    } else {
        None
    }
}
#[inline(always)]
fn formats_present(format: u32) -> bool {
    match formats_row(format) {
        Some(row) => row.present != 0,
        None => false,
    }
}
#[inline(always)]
fn formats_field(format: u32, field: u8) -> u32 {
    // field: 0=vtx, 1=tex, 2=rb, 3=swap
    match formats_row(format) {
        Some(row) => match field {
            0 => row.vtx,
            1 => row.tex,
            2 => row.rb,
            _ => row.swap,
        },
        None => 0,
    }
}

unsafe fn fd6_pipe2swap(format: u32, tile_mode: u32, is_mutable: bool) -> u32 {
    if !formats_present(format) {
        return WZYX;
    }
    if tile_mode != 0 && !is_mutable {
        return WZYX;
    }
    formats_field(format, 3)
}

#[no_mangle]
pub unsafe extern "C" fn fd6_vertex_format(format: u32) -> u32 {
    if !formats_present(format) {
        return FMT6_NONE;
    }
    formats_field(format, 0)
}

#[no_mangle]
pub unsafe extern "C" fn fd6_vertex_swap(format: u32) -> u32 {
    fd6_pipe2swap(format, TILE6_LINEAR, false)
}

#[no_mangle]
pub unsafe extern "C" fn fd6_texture_format(format: u32, tile_mode: u32, is_mutable: bool) -> u32 {
    if !formats_present(format) {
        return FMT6_NONE;
    }
    if tile_mode == 0 || is_mutable {
        match format {
            PIPE_FORMAT_A1R5G5B5_UNORM | PIPE_FORMAT_A1B5G5R5_UNORM => return FMT6_1_5_5_5_UNORM,
            PIPE_FORMAT_Y8_UNORM => return FMT6_8_UNORM,
            _ => {}
        }
    }
    formats_field(format, 1)
}

#[no_mangle]
pub unsafe extern "C" fn fd6_texture_format_supported(
    info: *const u8, format: u32, tile_mode: u32, is_mutable: bool
) -> bool {
    if !info.is_null() {
        let has_astc_hdr = rbool(info, OFF_DEV_HAS_ASTC_HDR);
        if !has_astc_hdr {
            match format {
                PIPE_FORMAT_ASTC_4x4_FLOAT
                | PIPE_FORMAT_ASTC_5x4_FLOAT
                | PIPE_FORMAT_ASTC_5x5_FLOAT
                | PIPE_FORMAT_ASTC_6x5_FLOAT
                | PIPE_FORMAT_ASTC_6x6_FLOAT
                | PIPE_FORMAT_ASTC_8x5_FLOAT
                | PIPE_FORMAT_ASTC_8x6_FLOAT
                | PIPE_FORMAT_ASTC_8x8_FLOAT
                | PIPE_FORMAT_ASTC_10x5_FLOAT
                | PIPE_FORMAT_ASTC_10x6_FLOAT
                | PIPE_FORMAT_ASTC_10x8_FLOAT
                | PIPE_FORMAT_ASTC_10x10_FLOAT
                | PIPE_FORMAT_ASTC_12x10_FLOAT
                | PIPE_FORMAT_ASTC_12x12_FLOAT => return false,
                _ => {}
            }
        }
        let is_a702 = rbool(info, OFF_DEV_IS_A702);
        if is_a702 {
            match format {
                PIPE_FORMAT_BPTC_RGBA_UNORM
                | PIPE_FORMAT_BPTC_SRGBA
                | PIPE_FORMAT_BPTC_RGB_FLOAT
                | PIPE_FORMAT_BPTC_RGB_UFLOAT => return false,
                _ => {}
            }
        }
    }
    fd6_texture_format(format, tile_mode, is_mutable) != FMT6_NONE
}

#[no_mangle]
pub unsafe extern "C" fn fd6_texture_swap(format: u32, tile_mode: u32, is_mutable: bool) -> u32 {
    if tile_mode == 0 || is_mutable {
        match format {
            PIPE_FORMAT_A1R5G5B5_UNORM => return WZYX,
            PIPE_FORMAT_A1B5G5R5_UNORM => return WXYZ,
            _ => {}
        }
    }
    if format == PIPE_FORMAT_X24S8_UINT {
        return 3; // XYZW
    }
    fd6_pipe2swap(format, tile_mode, is_mutable)
}

#[no_mangle]
pub unsafe extern "C" fn fd6_color_format(format: u32, tile_mode: u32) -> u32 {
    if !formats_present(format) {
        return FMT6_NONE;
    }
    if tile_mode == 0 && format == PIPE_FORMAT_Y8_UNORM {
        return FMT6_8_UNORM;
    }
    formats_field(format, 2)
}

#[no_mangle]
pub unsafe extern "C" fn fd6_color_format_supported(info: *const u8, format: u32, tile_mode: u32) -> bool {
    if !info.is_null() {
        let chip = ru8(info, 0) as u32;
        if chip < 7 && format == PIPE_FORMAT_R9G9B9E5_FLOAT {
            return false;
        }
    }
    fd6_color_format(format, tile_mode) != FMT6_NONE
}

#[no_mangle]
pub unsafe extern "C" fn fd6_color_swap(format: u32, tile_mode: u32, is_mutable: bool) -> u32 {
    fd6_pipe2swap(format, tile_mode, is_mutable)
}

// ---- Bitfield helpers for layout flags byte (offset 264) ----
// ubwc:1, layer_first:1, tile_all:1, is_mutable:1, tile_mode:2
#[inline(always)]
unsafe fn l_ubwc(p: *const u8) -> bool { ru8(p, OFF_L_FLAGS) & 0x01 != 0 }
#[inline(always)]
unsafe fn l_set_ubwc(p: *mut u8, v: bool) {
    let f = ru8(p, OFF_L_FLAGS);
    wu8(p, OFF_L_FLAGS, if v { f | 0x01 } else { f & !0x01 });
}
#[inline(always)]
unsafe fn l_layer_first(p: *const u8) -> bool { ru8(p, OFF_L_FLAGS) & 0x02 != 0 }
#[inline(always)]
unsafe fn l_set_layer_first(p: *mut u8, v: bool) {
    let f = ru8(p, OFF_L_FLAGS);
    wu8(p, OFF_L_FLAGS, if v { f | 0x02 } else { f & !0x02 });
}
#[inline(always)]
unsafe fn l_tile_all(p: *const u8) -> bool { ru8(p, OFF_L_FLAGS) & 0x04 != 0 }
#[inline(always)]
unsafe fn l_set_tile_all(p: *mut u8, v: bool) {
    let f = ru8(p, OFF_L_FLAGS);
    wu8(p, OFF_L_FLAGS, if v { f | 0x04 } else { f & !0x04 });
}
#[inline(always)]
unsafe fn l_is_mutable(p: *const u8) -> bool { ru8(p, OFF_L_FLAGS) & 0x08 != 0 }
#[inline(always)]
unsafe fn l_set_is_mutable(p: *mut u8, v: bool) {
    let f = ru8(p, OFF_L_FLAGS);
    wu8(p, OFF_L_FLAGS, if v { f | 0x08 } else { f & !0x08 });
}
#[inline(always)]
unsafe fn l_tile_mode(p: *const u8) -> u32 { ((ru8(p, OFF_L_FLAGS) & 0x30) >> 4) as u32 }
#[inline(always)]
unsafe fn l_set_tile_mode(p: *mut u8, v: u32) {
    let f = ru8(p, OFF_L_FLAGS) & !0x30u8;
    wu8(p, OFF_L_FLAGS, f | (((v & 3) as u8) << 4));
}

#[inline(always)]
unsafe fn slice_ptr(layout: *mut u8, level: usize) -> *mut u8 {
    layout.add(OFF_L_SLICES + level * SIZEOF_FDL_SLICE)
}
#[inline(always)]
unsafe fn ubwc_slice_ptr(layout: *mut u8, level: usize) -> *mut u8 {
    layout.add(OFF_L_UBWC_SLICES + level * SIZEOF_FDL_SLICE)
}

unsafe fn fdl6_is_r8g8_layout(layout: *const u8) -> bool {
    ru8(layout, OFF_L_CPP) == 2
        && util_format_get_nr_components(ru32(layout, OFF_L_FORMAT)) == 2
        && !l_is_mutable(layout)
}

unsafe fn fdl_level_linear(layout: *const u8, level: i32) -> bool {
    if l_tile_all(layout) {
        return false;
    }
    let w = u_minify(ru32(layout, OFF_L_WIDTH0), level as u32);
    w < ru32(layout, OFF_L_LINEAR_FALLBACK_THRESHOLD_TEXELS)
}

unsafe fn fdl_tile_mode(layout: *const u8, level: i32) -> u32 {
    let tm = l_tile_mode(layout);
    if tm != 0 && fdl_level_linear(layout, level) {
        0
    } else {
        tm
    }
}

unsafe fn fdl_ubwc_enabled(layout: *const u8, level: i32) -> bool {
    l_ubwc(layout) && !fdl_level_linear(layout, level)
}

unsafe fn fdl_pitch(layout: *const u8, level: u32) -> u32 {
    let shift = ru8(layout, OFF_L_PITCHALIGN) as u32;
    let a = if shift >= 32 { 0 } else { 1u32 << shift };
    align(u_minify(ru32(layout, OFF_L_PITCH0), level), a)
}

unsafe fn fdl_ubwc_pitch(layout: *const u8, level: u32) -> u32 {
    if !l_ubwc(layout) {
        return 0;
    }
    align(u_minify(ru32(layout, OFF_L_UBWC_WIDTH0), level), RGB_TILE_WIDTH_ALIGNMENT)
}

unsafe fn fdl_sparse_miptail_size(layout: *const u8) -> u32 {
    let tail = ru32(layout, OFF_L_MIP_TAIL_FIRST_LOD);
    let mips = ru32(layout, OFF_L_MIP_LEVELS);
    if tail == mips {
        return 0;
    }
    if (tail as usize) >= FDL_MAX_MIP_LEVELS {
        return 0;
    }
    let layer_size = ru64(layout, OFF_L_LAYER_SIZE);
    let tail_off = ru32(layout, OFF_L_SLICES + (tail as usize) * SIZEOF_FDL_SLICE);
    let s0_off = ru32(layout, OFF_L_SLICES);
    layer_size.wrapping_sub(tail_off.wrapping_sub(s0_off) as u64) as u32
}

unsafe fn fdl_linear_fallback_threshold_texels(layout: *const u8, info: *const u8) -> u32 {
    let in_blocks = if info.is_null() { false } else { rbool(info, OFF_DEV_SUPPORTS_LINEAR_MIPMAP_THRESHOLD_IN_BLOCKS) };
    if in_blocks {
        FDL_LINEAR_FALLBACK_THRESHOLD.wrapping_mul(util_format_get_blockwidth(ru32(layout, OFF_L_FORMAT)))
    } else {
        FDL_LINEAR_FALLBACK_THRESHOLD
    }
}

unsafe fn fdl_set_pitchalign(layout: *mut u8, pitchalign: u32) {
    let nblocksx = util_format_get_nblocksx(ru32(layout, OFF_L_FORMAT), ru32(layout, OFF_L_WIDTH0));
    wu8(layout, OFF_L_PITCHALIGN, pitchalign as u8);
    let a = if pitchalign >= 32 { 0 } else { 1u32 << pitchalign };
    let prod = nblocksx.wrapping_mul(ru8(layout, OFF_L_CPP) as u32);
    wu32(layout, OFF_L_PITCH0, align(prod, a));
}

unsafe fn fdl6_tile_alignment(layout: *mut u8, heightalign: *mut u32) {
    wu8(layout, OFF_L_PITCHALIGN, ru8(layout, OFF_L_CPP_SHIFT));
    wu32(heightalign as *mut u8, 0, 16);
    if fdl6_is_r8g8_layout(layout) || ru8(layout, OFF_L_CPP) == 1 {
        wu8(layout, OFF_L_PITCHALIGN, 1);
        wu32(heightalign as *mut u8, 0, 32);
    } else if ru8(layout, OFF_L_CPP) == 2 {
        wu8(layout, OFF_L_PITCHALIGN, 2);
    }
    wu32(layout, OFF_L_BASE_ALIGN, 4096);
}

// ---- Layout functions (7) ----

#[no_mangle]
pub unsafe extern "C" fn fdl6_get_ubwc_blockwidth(
    layout: *const u8, blockwidth: *mut u32, blockheight: *mut u32
) {
    if layout.is_null() {
        return;
    }
    let format = ru32(layout, OFF_L_FORMAT);
    let num_planes = util_format_get_num_planes(format);
    let plane = ru32(layout, OFF_L_PLANE);

    if fdl6_is_r8g8_layout(layout) || (num_planes == 2 && plane == 1) {
        if !blockwidth.is_null() { wu32(blockwidth as *mut u8, 0, 16); }
        if !blockheight.is_null() { wu32(blockheight as *mut u8, 0, 8); }
        return;
    }

    if format == PIPE_FORMAT_Y8_UNORM || (num_planes == 2 && plane == 0) {
        if !blockwidth.is_null() { wu32(blockwidth as *mut u8, 0, 32); }
        if !blockheight.is_null() { wu32(blockheight as *mut u8, 0, 8); }
        return;
    }

    let cpp = ru8(layout, OFF_L_CPP) as u32;
    let nr_samples = ru32(layout, OFF_L_NR_SAMPLES);
    if nr_samples != 0 && (cpp / nr_samples) <= 2 && nr_samples > 1 {
        let (bw, bh) = match nr_samples {
            2 => (8, 4),
            4 => (4, 4),
            8 => (4, 2),
            _ => (0, 0), // UNREACHABLE in C
        };
        if !blockwidth.is_null() { wu32(blockwidth as *mut u8, 0, bw); }
        if !blockheight.is_null() { wu32(blockheight as *mut u8, 0, bh); }
        return;
    }

    // blocksize table indexed by fdl_cpp_shift(layout)
    const BLOCKSIZE: [(u32, u32); 8] = [
        (16, 4), (16, 4), (16, 4), (8, 4), (4, 4), (4, 2), (0, 0), (0, 0),
    ];
    let idx = ru8(layout, OFF_L_CPP_SHIFT) as usize;
    let (bw, bh) = match BLOCKSIZE.get(idx) { Some(v) => *v, None => (0, 0) };
    if !blockwidth.is_null() { wu32(blockwidth as *mut u8, 0, bw); }
    if !blockheight.is_null() { wu32(blockheight as *mut u8, 0, bh); }
}

#[no_mangle]
pub unsafe extern "C" fn fdl_get_sparse_block_size(
    format: u32, nr_samples: u32, blockwidth: *mut u32, blockheight: *mut u32
) {
    if blockwidth.is_null() || blockheight.is_null() {
        return;
    }
    let bs = util_format_get_blocksize(format);
    let res: Option<(u32, u32)> = match nr_samples {
        1 => match bs {
            1 => Some((256, 256)),
            2 => Some((256, 128)),
            4 => Some((128, 128)),
            8 => Some((128, 64)),
            16 => Some((64, 64)),
            _ => None,
        },
        2 => match bs {
            1 => Some((128, 256)),
            2 => Some((128, 128)),
            4 => Some((64, 128)),
            8 => Some((64, 64)),
            16 => Some((32, 64)),
            _ => None,
        },
        4 => match bs {
            1 => Some((128, 128)),
            2 => Some((128, 64)),
            4 => Some((64, 64)),
            8 => Some((64, 32)),
            16 => Some((32, 32)),
            _ => None,
        },
        8 => match bs {
            1 => Some((64, 128)),
            2 => Some((64, 64)),
            4 => Some((32, 64)),
            8 => Some((32, 32)),
            16 => Some((16, 32)),
            _ => None,
        },
        _ => None, // 16X MSAA not supported -> UNREACHABLE in C
    };
    if let Some((bw, bh)) = res {
        wu32(blockwidth as *mut u8, 0, bw);
        wu32(blockheight as *mut u8, 0, bh);
    } else {
        wu32(blockwidth as *mut u8, 0, 0);
        wu32(blockheight as *mut u8, 0, 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn fdl_layout_buffer(layout: *mut u8, size: u32) {
    if layout.is_null() { return; }
    wu32(layout, OFF_L_WIDTH0, size);
    wu32(layout, OFF_L_PITCH0, size);
    wu32(layout, OFF_L_HEIGHT0, 1);
    wu32(layout, OFF_L_DEPTH0, 1);
    wu8(layout, OFF_L_CPP, 1);
    wu8(layout, OFF_L_CPP_SHIFT, 0);
    wu64(layout, OFF_L_SIZE, size as u64);
    wu32(layout, OFF_L_FORMAT, PIPE_FORMAT_R8_UINT);
    wu32(layout, OFF_L_NR_SAMPLES, 1);
}

#[no_mangle]
pub unsafe extern "C" fn fdl_tile_mode_desc(layout: *const u8, level: c_int) -> *const c_char {
    if !layout.is_null() {
        if fdl_ubwc_enabled(layout, level as i32) {
            return b"UBWC\0".as_ptr() as *const c_char;
        } else if fdl_tile_mode(layout, level as i32) == 0 {
            return b"linear\0".as_ptr() as *const c_char;
        }
    }
    b"tiled\0".as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn fdl_dump_layout(layout: *mut u8) {
    if layout.is_null() { return; }
    let mut level: u32 = 0;
    while (level as usize) < FDL_MAX_MIP_LEVELS {
        let sp = slice_ptr(layout, level as usize);
        let size0 = ru32(sp, 4);
        if size0 == 0 { break; }
        let ub = ubwc_slice_ptr(layout, level as usize);
        let pitch = fdl_pitch(layout, level);
        let aligned_h = if pitch != 0 { size0 / pitch } else { 0 };
        let desc = fdl_tile_mode_desc(layout, level as c_int);
        let mut_str: *const c_char = if l_is_mutable(layout) { b"mutable\0".as_ptr() as *const c_char } else { b"\0".as_ptr() as *const c_char };
        // PRIu64 on aarch64-linux-android (bionic) is "lu"
        fprintf(
            stderr,
            b"%s: %ux%ux%u@%ux%u:\t%2u: stride=%4u, size=%6u,%6u, aligned_height=%3u, offset=0x%x,0x%x, layersz %5lu,%5lu %s %s\n\0".as_ptr() as *const c_char,
            util_format_name_rs(ru32(layout, OFF_L_FORMAT)),
            u_minify(ru32(layout, OFF_L_WIDTH0), level),
            u_minify(ru32(layout, OFF_L_HEIGHT0), level),
            u_minify(ru32(layout, OFF_L_DEPTH0), level),
            ru8(layout, OFF_L_CPP) as u32,
            ru32(layout, OFF_L_NR_SAMPLES),
            level,
            pitch,
            size0,
            ru32(ub, 4),
            aligned_h,
            ru32(sp, 0),
            ru32(ub, 0),
            ru64(layout, OFF_L_LAYER_SIZE),
            ru64(layout, OFF_L_UBWC_LAYER_SIZE),
            desc,
            mut_str,
        );
        level += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn fdl6_layout_multiplanar_image(
    y_layout: *mut u8, uv_layout: *mut u8, mip_levels: u32
) -> u64 {
    if y_layout.is_null() || uv_layout.is_null() { return 0; }
    let count = if (mip_levels as usize) > FDL_MAX_MIP_LEVELS { FDL_MAX_MIP_LEVELS } else { mip_levels as usize };
    if l_ubwc(y_layout) {
        let y_ubwc_size = ru64(y_layout, OFF_L_UBWC_LAYER_SIZE);
        let y_pixel_size = ru64(y_layout, OFF_L_SIZE).wrapping_sub(y_ubwc_size);
        let uv_offset = y_ubwc_size.wrapping_add(y_pixel_size);
        let mut i = 0usize;
        while i < count {
            let ub = ubwc_slice_ptr(uv_layout, i);
            let sp = slice_ptr(uv_layout, i);
            wu32(ub, 0, (ru32(ub, 0) as u64).wrapping_add(uv_offset) as u32);
            wu32(sp, 0, (ru32(sp, 0) as u64).wrapping_add(uv_offset) as u32);
            i += 1;
        }
        uv_offset.wrapping_add(ru64(uv_layout, OFF_L_SIZE))
    } else {
        let y_aligned = align64(ru64(y_layout, OFF_L_SIZE), 4096);
        let mut i = 0usize;
        while i < count {
            let sp = slice_ptr(uv_layout, i);
            wu32(sp, 0, (ru32(sp, 0) as u64).wrapping_add(y_aligned) as u32);
            i += 1;
        }
        y_aligned.wrapping_add(ru64(uv_layout, OFF_L_SIZE))
    }
}

#[no_mangle]
pub unsafe extern "C" fn fdl6_layout_image(
    layout: *mut u8, info: *const u8, params: *const u8, explicit_layout: *const u8
) -> bool {
    if layout.is_null() { return false; }
    ptr::write_bytes(layout, 0u8, SIZEOF_FDL_LAYOUT);
    // Keep marker alive and referenced in the exported code
    core::ptr::read_volatile(RUST_FDL_MARKER.as_ptr());
    if params.is_null() { return false; }

    let mut offset: u32 = 0;
    let mut heightalign: u32 = 0;

    let format = ru32(params, OFF_P_FORMAT);
    let nr_samples = ru32(params, OFF_P_NR_SAMPLES);
    let width0 = ru32(params, OFF_P_WIDTH0);
    let height0 = ru32(params, OFF_P_HEIGHT0);
    let depth0 = ru32(params, OFF_P_DEPTH0);
    let mip_levels = ru32(params, OFF_P_MIP_LEVELS);
    let array_size = ru32(params, OFF_P_ARRAY_SIZE);
    let params_tile_mode = ru32(params, OFF_P_TILE_MODE);
    let params_ubwc = rbool(params, OFF_P_UBWC);
    let force_ubwc = rbool(params, OFF_P_FORCE_UBWC);
    let is_3d = rbool(params, OFF_P_IS_3D);
    let is_mut = rbool(params, OFF_P_IS_MUTABLE);
    let sparse = rbool(params, OFF_P_SPARSE);
    let force_disable_linear_fallback = rbool(params, OFF_P_FORCE_DISABLE_LINEAR_FALLBACK);
    let plane = ru32(params, OFF_P_PLANE);

    wu32(layout, OFF_L_WIDTH0, width0);
    wu32(layout, OFF_L_HEIGHT0, height0);
    wu32(layout, OFF_L_DEPTH0, depth0);
    wu32(layout, OFF_L_MIP_LEVELS, mip_levels);

    let bs = util_format_get_blocksize(format);
    let cpp = (bs as u8).wrapping_mul(nr_samples as u8);
    wu8(layout, OFF_L_CPP, cpp);
    wu8(layout, OFF_L_CPP_SHIFT, ffs_u32(cpp as u32).wrapping_sub(1) as u8);

    wu32(layout, OFF_L_FORMAT, format);
    wu32(layout, OFF_L_NR_SAMPLES, nr_samples);
    l_set_layer_first(layout, !is_3d);
    l_set_is_mutable(layout, is_mut);
    l_set_ubwc(layout, params_ubwc);
    l_set_tile_mode(layout, params_tile_mode);
    wu32(layout, OFF_L_PLANE, plane);

    let sparse_blocksize: u32 = 65536;
    let mut sparse_blockwidth: u32 = 0;
    let mut sparse_blockheight: u32 = 0;
    let mut ubwc_blockwidth: u32 = 0;
    let mut ubwc_blockheight: u32 = 0;

    if !util_is_power_of_two_or_zero(cpp as u32) {
        l_set_ubwc(layout, false);
    } else {
        fdl6_get_ubwc_blockwidth(layout, &mut ubwc_blockwidth, &mut ubwc_blockheight);
        fdl_get_sparse_block_size(format, nr_samples, &mut sparse_blockwidth, &mut sparse_blockheight);

        if depth0 > 1 && mip_levels > 1 {
            l_set_ubwc(layout, false);
        }
        if ubwc_blockwidth == 0 {
            l_set_ubwc(layout, false);
        }
    }

    let lft = fdl_linear_fallback_threshold_texels(layout, info);
    wu32(layout, OFF_L_LINEAR_FALLBACK_THRESHOLD_TEXELS, lft);

    if !force_ubwc && width0 < lft {
        l_set_ubwc(layout, false);
        if !util_format_is_depth_or_stencil(format) {
            l_set_tile_mode(layout, TILE6_LINEAR);
        }
    }

    if util_format_is_depth_or_stencil(format) {
        l_set_tile_all(layout, true);
    }

    let has_ubwc_lf = if info.is_null() { false } else { rbool(info, OFF_DEV_HAS_UBWC_LINEAR_MIPMAP_FALLBACK) };
    if l_ubwc(layout) && !has_ubwc_lf {
        l_set_tile_all(layout, true);
    }

    if l_tile_mode(layout) != TILE6_LINEAR && force_disable_linear_fallback {
        l_set_tile_all(layout, true);
    }

    let layers_in_level: u32 = if l_layer_first(layout) { 1 } else { array_size };

    if l_tile_mode(layout) != 0 {
        fdl6_tile_alignment(layout, &mut heightalign);
    } else {
        wu32(layout, OFF_L_BASE_ALIGN, 64);
        wu8(layout, OFF_L_PITCHALIGN, 0);

        if util_is_power_of_two_or_zero(cpp as u32) {
            if cpp > 4 {
                wu8(layout, OFF_L_PITCHALIGN, ru8(layout, OFF_L_CPP_SHIFT).wrapping_sub(2));
            }
            if explicit_layout.is_null() {
                wu8(layout, OFF_L_PITCHALIGN, ru8(layout, OFF_L_CPP_SHIFT));
            }
        } else {
            let cs = ffs_u32(util_next_power_of_two(cpp as u32)).wrapping_sub(1) as u8;
            wu8(layout, OFF_L_CPP_SHIFT, cs);
            wu8(layout, OFF_L_PITCHALIGN, cs);
        }
        heightalign = 1;
    }

    let pa = (ru8(layout, OFF_L_PITCHALIGN) as u32).wrapping_add(6);
    fdl_set_pitchalign(layout, pa);

    if !explicit_layout.is_null() {
        offset = ru32(explicit_layout, OFF_E_OFFSET);
        wu32(layout, OFF_L_PITCH0, ru32(explicit_layout, OFF_E_PITCH));
        let pa_shift = ru8(layout, OFF_L_PITCHALIGN) as u32;
        let a = if pa_shift >= 32 { 0 } else { 1u32 << pa_shift };
        let p0 = ru32(layout, OFF_L_PITCH0);
        if align(p0, a) != p0 {
            return false;
        }
    }

    let mut ubwc_width0 = width0;
    let mut ubwc_height0 = height0;
    let mut ubwc_tile_height_alignment = RGB_TILE_HEIGHT_ALIGNMENT;

    if l_ubwc(layout) {
        if mip_levels > 1 {
            ubwc_width0 = util_next_power_of_two(width0);
            ubwc_height0 = util_next_power_of_two(height0);
            ubwc_tile_height_alignment = 64;
        }
        let ubw_div = if ubwc_blockwidth != 0 { ubwc_width0.wrapping_add(ubwc_blockwidth.wrapping_sub(1)) / ubwc_blockwidth } else { 0 };
        let ubh_div = if ubwc_blockheight != 0 { ubwc_height0.wrapping_add(ubwc_blockheight.wrapping_sub(1)) / ubwc_blockheight } else { 0 };
        wu32(layout, OFF_L_UBWC_WIDTH0, align(ubw_div, RGB_TILE_WIDTH_ALIGNMENT));
        ubwc_height0 = align(ubh_div, ubwc_tile_height_alignment);
    } else {
        wu32(layout, OFF_L_UBWC_WIDTH0, 0);
        ubwc_height0 = 0;
        wu64(layout, OFF_L_UBWC_LAYER_SIZE, 0);
    }

    let mut min_3d_layer_size: u32 = 0;
    let mut in_sparse_miptail = false;

    let max_levels = if (mip_levels as usize) > FDL_MAX_MIP_LEVELS { FDL_MAX_MIP_LEVELS } else { mip_levels as usize };
    let mut level_us: usize = 0;
    while level_us < max_levels {
        let level = level_us as u32;
        let depth = u_minify(depth0, level);
        let sp = slice_ptr(layout, level_us);
        let ub = ubwc_slice_ptr(layout, level_us);
        let tile_mode = fdl_tile_mode(layout, level as i32);
        let pitch = fdl_pitch(layout, level);
        let width = u_minify(width0, level);
        let height = u_minify(height0, level);

        let nblocksx = util_format_get_nblocksx(format, width);
        let mut nblocksy = util_format_get_nblocksy(format, height);

        if sparse && (nblocksx < sparse_blockwidth || nblocksy < sparse_blockheight) && !in_sparse_miptail {
            in_sparse_miptail = true;
            wu32(layout, OFF_L_MIP_TAIL_FIRST_LOD, level);
        }

        if tile_mode != 0 {
            nblocksy = align(nblocksy, heightalign);
        }
        if level == mip_levels.wrapping_sub(1) {
            nblocksy = align(nblocksy, 4);
        }

        wu32(sp, 0, (offset as u64).wrapping_add(ru64(layout, OFF_L_SIZE)) as u32);

        let size0: u32;
        if is_3d {
            if level == 0 {
                size0 = align(nblocksy.wrapping_mul(pitch), 4096);
                wu32(sp, 4, size0);
            } else if min_3d_layer_size != 0 {
                size0 = min_3d_layer_size;
                wu32(sp, 4, size0);
            } else {
                let s0_size0 = ru32(slice_ptr(layout, 0), 4);
                let mut sz0 = u_minify(s0_size0, level.wrapping_mul(2));
                let p_cur = fdl_pitch(layout, level);
                if p_cur != fdl_pitch(layout, level.wrapping_sub(1)) / 2 {
                    min_3d_layer_size = nblocksy.wrapping_mul(pitch);
                    sz0 = min_3d_layer_size;
                }
                if sz0 < nblocksy.wrapping_mul(pitch) {
                    min_3d_layer_size = nblocksy.wrapping_mul(pitch);
                    sz0 = min_3d_layer_size;
                }
                if align(sz0, 4096) != sz0 {
                    min_3d_layer_size = align(sz0, 4096);
                    sz0 = min_3d_layer_size;
                }
                size0 = sz0;
                wu32(sp, 4, size0);
            }
        } else {
            size0 = nblocksy.wrapping_mul(pitch);
            wu32(sp, 4, size0);
        }

        let add_bytes = (size0.wrapping_mul(depth).wrapping_mul(layers_in_level)) as u64;
        wu64(layout, OFF_L_SIZE, ru64(layout, OFF_L_SIZE).wrapping_add(add_bytes));

        if l_ubwc(layout) && tile_mode != TILE6_LINEAR {
            wu64(layout, OFF_L_SIZE, align64(ru64(layout, OFF_L_SIZE), 4096));
            let meta_pitch = fdl_ubwc_pitch(layout, level);
            let meta_height = align(u_minify(ubwc_height0, level), ubwc_tile_height_alignment);
            let ub_size0 = align(meta_pitch.wrapping_mul(meta_height), UBWC_PLANE_SIZE_ALIGNMENT);
            wu32(ub, 4, ub_size0);
            wu32(ub, 0, (offset as u64).wrapping_add(ru64(layout, OFF_L_UBWC_LAYER_SIZE)) as u32);
            wu64(layout, OFF_L_UBWC_LAYER_SIZE, ru64(layout, OFF_L_UBWC_LAYER_SIZE).wrapping_add(ub_size0 as u64));
        }
        level_us += 1;
    }

    if l_layer_first(layout) {
        wu64(layout, OFF_L_LAYER_SIZE, align64(ru64(layout, OFF_L_SIZE), 4096));
    }

    if l_layer_first(layout) && explicit_layout.is_null() {
        if sparse {
            if !in_sparse_miptail {
                wu32(layout, OFF_L_MIP_TAIL_FIRST_LOD, mip_levels);
            }
            let mut mip_tail_size = fdl_sparse_miptail_size(layout);
            if mip_tail_size == 0 {
                let last_idx = mip_levels.wrapping_sub(1) as usize;
                if last_idx < FDL_MAX_MIP_LEVELS {
                    mip_tail_size = ru32(slice_ptr(layout, last_idx), 4);
                }
            }
            let pad = (sparse_blocksize.wrapping_sub(mip_tail_size)) % sparse_blocksize;
            wu64(layout, OFF_L_LAYER_SIZE, ru64(layout, OFF_L_LAYER_SIZE).wrapping_add(pad as u64));
        }
        wu64(layout, OFF_L_SIZE, ru64(layout, OFF_L_LAYER_SIZE).wrapping_mul(array_size as u64));
    }

    if l_ubwc(layout) {
        let shift_amt = ru64(layout, OFF_L_UBWC_LAYER_SIZE)
            .wrapping_mul(array_size as u64)
            .wrapping_mul(depth0 as u64);
        let mut l2 = 0usize;
        while l2 < max_levels {
            let sp = slice_ptr(layout, l2);
            wu32(sp, 0, (ru32(sp, 0) as u64).wrapping_add(shift_amt) as u32);
            l2 += 1;
        }
        wu64(layout, OFF_L_SIZE, ru64(layout, OFF_L_SIZE).wrapping_add(shift_amt));
    }

    wu64(layout, OFF_L_SIZE, ru64(layout, OFF_L_SIZE).wrapping_add(offset as u64));

    true
}

#[cfg(test)]
mod tests {
    use super::*;

    // Stub Mesa's util_format_description for host unit tests that only touch
    // non-desc helpers (or null desc paths). Linking tests is self-contained.
    #[no_mangle]
    unsafe extern "C" fn util_format_description(_format: u32) -> *const u8 {
        ptr::null()
    }

    #[test]
    fn table_has_expected_dimensions_and_rows() {
        assert_eq!(FORMATS_COUNT, 481);
        assert_eq!(FORMATS.len(), 481);
        // Pipe format 0 (PIPE_FORMAT_NONE) is not present -> FMT6_NONE.
        assert!(!formats_present(0));
        assert_eq!(formats_field(0, 0), 0);
        // Out-of-range format never indexes out of bounds.
        assert!(!formats_present(481));
        assert!(!formats_present(u32::MAX));
        unsafe {
            assert_eq!(fd6_vertex_format(0), FMT6_NONE);
            assert_eq!(fd6_texture_format(u32::MAX, 0, false), FMT6_NONE);
            assert_eq!(fd6_color_format(u32::MAX, 2), FMT6_NONE);
        }
    }

    #[test]
    fn depth_and_linear_swaps_match_c_rules() {
        unsafe {
        assert_eq!(fd6_pipe2depth(PIPE_FORMAT_Z16_UNORM), DEPTH6_16);
        assert_eq!(fd6_pipe2depth(PIPE_FORMAT_Z24_UNORM_S8_UINT), DEPTH6_24_8);
        assert_eq!(fd6_pipe2depth(PIPE_FORMAT_Z32_FLOAT), DEPTH6_32);
        assert_eq!(fd6_pipe2depth(PIPE_FORMAT_NONE), !0u32);
        // For !present formats fd6_pipe2swap returns WZYX(0) even before field lookup.
        assert_eq!(fd6_vertex_swap(0), WZYX);
        assert_eq!(fd6_texture_swap(0, 2, true), WZYX);
        }
    }

    #[test]
    fn null_pointers_are_safe() {
        unsafe {
            assert!(!fdl6_layout_image(ptr::null_mut(), ptr::null(), ptr::null(), ptr::null()));
            assert_eq!(fdl6_layout_multiplanar_image(ptr::null_mut(), ptr::null_mut(), 4), 0);
            fdl_layout_buffer(ptr::null_mut(), 16);
            fdl6_get_ubwc_blockwidth(ptr::null(), ptr::null_mut(), ptr::null_mut());
            fdl_get_sparse_block_size(0, 99, ptr::null_mut(), ptr::null_mut());
            fdl_dump_layout(ptr::null_mut());
            assert!(!fdl_tile_mode_desc(ptr::null(), 0).is_null());
        }
    }

    #[test]
    fn align_and_u_minify_behave_like_c() {
        assert_eq!(align(65, 64), 128);
        assert_eq!(align(64, 64), 64);
        assert_eq!(align(10, 0), 10);
        assert_eq!(align64(4097, 4096), 8192);
        assert_eq!(u_minify(100, 2), 25);
        assert_eq!(u_minify(3, 2), 1);
        assert_eq!(u_minify(1, 5), 1);
        assert_eq!(util_next_power_of_two(1), 1);
        assert_eq!(util_next_power_of_two(17), 32);
        assert_eq!(ffs_u32(0), 0);
        assert_eq!(ffs_u32(8), 4);
    }
}

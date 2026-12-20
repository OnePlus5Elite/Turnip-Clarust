use std::fs;
use std::path::{Path, PathBuf};

fn die(msg: impl std::fmt::Display) -> ! {
    eprintln!("{msg}");
    std::process::exit(1);
}

fn read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| die(format!("{path}: {e}")))
}

fn write(path: &str, content: &str) {
    fs::write(path, content).unwrap_or_else(|e| die(format!("{path}: {e}")))
}

fn exists(path: &str) -> bool {
    Path::new(path).exists()
}

fn replace_once(path: &str, old: &str, new: &str, what: &str) -> bool {
    let mut text = read(path);
    if text.contains(new) {
        println!("{path}: {what} already present upstream");
        return false;
    }
    if !text.contains(old) {
        die(format!("{path}: anchor missing for {what}"));
    }
    text = text.replacen(old, new, 1);
    write(path, &text);
    println!("{path}: {what}");
    true
}

fn replace_once_warn(path: &str, old: &str, new: &str, what: &str) -> bool {
    if !exists(path) {
        eprintln!("  WARNING: {path} missing - skipping {what}");
        return false;
    }
    let mut text = read(path);
    if text.contains(new) {
        println!("{path}: {what} already present upstream");
        return false;
    }
    if !text.contains(old) {
        eprintln!("  WARNING: {path}: anchor missing for {what}; skipping");
        return false;
    }
    text = text.replacen(old, new, 1);
    write(path, &text);
    println!("{path}: {what}");
    true
}

fn replace_once_soft(path: &str, old: &str, new: &str, what: &str) -> bool {
    if !exists(path) {
        eprintln!("  WARNING: {path} missing - skipping {what}");
        return false;
    }
    let mut text = read(path);
    if text.contains(new) {
        println!("  {path}: {what} already applied");
        return false;
    }
    if !text.contains(old) {
        eprintln!("  WARNING: {path}: anchor absent for {what} - upstream refactored? skipping");
        return false;
    }
    text = text.replacen(old, new, 1);
    write(path, &text);
    println!("  {path}: {what} applied");
    true
}

fn cmd_mesa_edit(args: &[String]) {
    if args.len() != 4 {
        die("mesa_edit usage: mesa_edit <path> <old> <new> <what>");
    }
    replace_once(&args[0], &args[1], &args[2], &args[3]);
}

fn cmd_a8xx_gpu_ids() {
    let path = "src/freedreno/common/freedreno_devices.py";
    let mut text = read(path);
    let mut changed = false;

    let _put_ids = |text: &mut String, changed: &mut bool, anchor_ids: &[&str], wanted: &[(&str, &str)], desc: &str| {
        let mut found_idx: Option<usize> = None;
        for cand in anchor_ids {
            let needle = format!("GPUId(chip_id={}", cand);
            if let Some(i) = text.find(&needle) {
                // find line end
                let line_end = text[i..].find('\n').map(|x| i + x).unwrap_or(text.len());
                found_idx = Some(line_end);
                break;
            }
            let needle2 = format!("GPUId(chip_id={}", cand.to_lowercase());
            if let Some(i) = text.to_lowercase().find(&needle2.to_lowercase()) {
                 let line_end = text[i..].find('\n').map(|x| i + x).unwrap_or(text.len());
                 found_idx = Some(line_end);
                 break;
            }
        }
        let found = found_idx.unwrap_or_else(|| die(format!("{path}: cannot locate {desc} group; upstream layout changed")));
        let start = text[..found].rfind("add_gpus([").unwrap_or_else(|| die(format!("{path}: cannot locate boundaries of {desc} group")));
        let stop_rel = text[found..].find("], A6xxGPUInfo(").unwrap_or_else(|| die(format!("{path}: cannot locate boundaries of {desc} group")));
        let stop = found + stop_rel;
        let mut additions = String::new();
        for (chip_id, name) in wanted {
            let needle = format!("GPUId(chip_id={}", chip_id);
            let needle_l = needle.to_lowercase();
            if text.to_lowercase().contains(&needle_l) {
                println!("{path}: {chip_id} already present");
            } else {
                additions.push_str(&format!("        GPUId(chip_id={chip_id}, name=\"Adreno (TM) {name}\"), # KGSL\n"));
            }
        }
        if !additions.is_empty() {
            text.insert_str(stop, &additions);
            *changed = true;
            let names: Vec<String> = wanted.iter().map(|x| x.0.to_string()).collect();
            println!("{path}: added {desc} IDs {}", names.join(", "));
        }
        let _ = start;
    };

    // A810/A812
    {
        let mut found_idx=None;
        for cand in ["0xffff44010000","0x44010000"] {
            let needle=format!("GPUId(chip_id={cand}");
            if let Some(i)=text.find(&needle){ found_idx=Some(i); break; }
        }
        let found = found_idx.unwrap_or_else(|| die(format!("{path}: cannot locate A810/A812 group; upstream layout changed")));
        let start = text[..found].rfind("add_gpus([").unwrap_or_else(|| die(format!("{path}: cannot locate boundaries of A810/A812 group")));
        let stop_rel = text[found..].find("], A6xxGPUInfo(").unwrap_or_else(|| die(format!("{path}: cannot locate boundaries of A810/A812 group")));
        let stop = found + stop_rel;
        let mut additions = String::new();
        for (chip_id, name) in [("0x44010000","810"),("0xffff44010200","812"),("0x44010200","812")] {
            let needle = format!("GPUId(chip_id={}", chip_id.to_lowercase());
            if text.to_lowercase().contains(&needle) { println!("{path}: {chip_id} already present"); }
            else { additions.push_str(&format!("        GPUId(chip_id={chip_id}, name=\"Adreno (TM) {name}\"), # KGSL\n")); }
        }
        if !additions.is_empty() { text.insert_str(stop, &additions); changed=true; println!("{path}: added A810/A812 IDs 0x44010000, 0xffff44010200, 0x44010200"); }
        let _=start;
    }
    // A829
    {
        let mut found_idx=None;
        for cand in ["0x44030a20","0x44030a00","0xffff44030a00"] {
            let needle=format!("GPUId(chip_id={cand}");
            if let Some(i)=text.to_lowercase().find(&needle.to_lowercase()){ found_idx=Some(i); break; }
        }
        let found = found_idx.unwrap_or_else(|| die(format!("{path}: cannot locate A829 group; upstream layout changed")));
        let stop_rel = text[found..].find("], A6xxGPUInfo(").unwrap_or_else(|| die(format!("{path}: cannot locate boundaries of A829 group")));
        let stop = found + stop_rel;
        let mut additions = String::new();
        for (chip_id, name) in [("0x44030A00","829"),("0xffff44030A00","829")] {
            let needle = format!("GPUId(chip_id={}", chip_id.to_lowercase());
            if text.to_lowercase().contains(&needle) { println!("{path}: {chip_id} already present"); }
            else { additions.push_str(&format!("        GPUId(chip_id={chip_id}, name=\"Adreno (TM) {name}\"), # KGSL\n")); }
        }
        if !additions.is_empty() { text.insert_str(stop, &additions); changed=true; println!("{path}: added A829 IDs 0x44030A00, 0xffff44030A00"); }
    }
    // 3-slice A840
    {
        let mut found_idx=None;
        for cand in ["0xffff44050A31","0x44050A31"] {
            let needle=format!("GPUId(chip_id={cand}");
            if let Some(i)=text.to_lowercase().find(&needle.to_lowercase()){ found_idx=Some(i); break; }
        }
        let found = found_idx.unwrap_or_else(|| die(format!("{path}: cannot locate 3-slice A840 group; upstream layout changed")));
        let stop_rel = text[found..].find("], A6xxGPUInfo(").unwrap_or_else(|| die(format!("{path}: cannot locate boundaries of 3-slice A840 group")));
        let stop = found + stop_rel;
        let mut additions = String::new();
        for (chip_id, name) in [("0x44041430","845"),("0x44051431","850")] {
            let needle = format!("GPUId(chip_id={}", chip_id.to_lowercase());
            if text.to_lowercase().contains(&needle) { println!("{path}: {chip_id} already present"); }
            else { additions.push_str(&format!("        GPUId(chip_id={chip_id}, name=\"Adreno (TM) {name}\"), # KGSL\n")); }
        }
        if !additions.is_empty() { text.insert_str(stop, &additions); changed=true; println!("{path}: added 3-slice A840 IDs 0x44041430, 0x44051431"); }
    }

    if changed { write(path, &text); }
}

fn cmd_a8xx_lrz_color_mask() {
    let path = "src/freedreno/vulkan/tu_cmd_buffer.cc";
    if !exists(path) { eprintln!("  WARNING: {path} missing - skipping A8xx LRZ workaround"); return; }
    let old = r#"      if ((rp->has_zs_self_dep || rp->sysmem_single_prim_mode) && !is_ccu_flush)
         tu_emit_cache_flush_ccu(cmd, cs, CCU_GMEM_COLOR | CCU_GMEM_DEPTH);
      else
         tu_emit_cache_flush_ccu(cmd, cs, CCU_GMEM_COLOR | CCU_DEPTH);

      tu6_emit_flushes<CHIP>(cmd, cs, seqno);
   }
}

/**
 * We are about to do one of:
 * - sysmem attachment resolve
 * - sysmem -> gmem transition blit
 * - sysmem attachment clear
 * so we need to "resolve" sysmem mode GMEM/CCU written to main memory if any of
 * these writes happened.
 */
static void
tu_resolve_sysmem(struct tu_cmd_buffer *cmd,
                  struct tu_cs *cs,
                  bool cc_conditional)
{"#;
    let new = r#"      if ((rp->has_zs_self_dep || rp->sysmem_single_prim_mode) && !is_ccu_flush)
         tu_emit_cache_flush_ccu(cmd, cs, CCU_GMEM_COLOR | CCU_GMEM_DEPTH);
      else
         tu_emit_cache_flush_ccu(cmd, cs, CCU_GMEM_COLOR | CCU_DEPTH);

      tu6_emit_flushes<CHIP>(cmd, cs, seqno);
   }
}

static bool
tu6_a8xx_color_mask_needs_lrz_workaround(const struct tu_cmd_buffer *cmd)
{
   /* MR !43301 fallback for A8xx: when all RT color channels are masked,
    * normal LRZ direction tracking can mis-evaluate. Keep depth writes
    * but force conservative LRZ state at those points.
    */
   if (CHIP != A8XX)
      return false;

   const struct tu_render_pass *rp = cmd->state.pass;
   const struct tu_subpass *subpass = cmd->state.subpass;

   if (!rp || !subpass)
      return false;

   if (subpass->depth_stencil_attachment == VK_ATTACHMENT_UNUSED)
      return false;

   if (subpass->color_count == 0)
      return false;

   const uint8_t *color_formats = rp->a8xx_color_formats[subpass->index];

   for (uint32_t i = 0; i < subpass->color_count; i++) {
      if (color_formats[i] == A8XX_FMT_NONE)
         continue;

      if (cmd->state.rb_mrt_control[i] & A8XX_RB_MRT_CONTROL_0_COMPONENT_ENABLE__MASK)
         return false;
   }

   return true;
}

/**
 * We are about to do one of:
 * - sysmem attachment resolve
 * - sysmem -> gmem transition blit
 * - sysmem attachment clear
 * so we need to "resolve" sysmem mode GMEM/CCU written to main memory if any of
 * these writes happened.
 */
static void
tu_resolve_sysmem(struct tu_cmd_buffer *cmd,
                  struct tu_cs *cs,
                  bool cc_conditional)
{"#;
    if !replace_once_warn(path, old, new, "added A8xx color-mask LRZ workaround helper") { return; }

    let old2 = r#"   tu6_emit_event_write<CHIP>(cmd, cs, FD_LRZ_DEPTH_VIEW);
   tu6_emit_lrz<CHIP>(cmd, cs, tiling);
}

template <chip CHIP>
static void
tu6_disable_lrz_via_depth_view(struct tu_cmd_buffer *cmd,
                               struct tu_cs *cs)
{
   /* Note: if we disable LRZ here, then LRZ is reapplied by
    * tu6_emit_lrz() and tu6_disable_lrz_via_depth_view() at each
    * RB_DEPTH_CNTL emission.  So it is a useless and even harmful
    * in case of self-dependencies.
    */
   if (cmd->state.pass->has_zs_self_dep)
      return;

   cmd->state.dirty |= TU_CMD_DIRTY_LRZ;
   cmd->state.lrz.valid = false;

   tu6_emit_event_write<CHIP>(cmd, cs, FD_LRZ_DEPTH_VIEW);

   /* Make sure that the disable takes effect if a draw follows. */
   cmd->state.dirty |= TU_CMD_DIRTY_LRZ;
}"#;
    let new2 = r#"   tu6_emit_event_write<CHIP>(cmd, cs, FD_LRZ_DEPTH_VIEW);
   tu6_emit_lrz<CHIP>(cmd, cs, tiling);
}

template <chip CHIP>
static void
tu6_a8xx_apply_lrz_color_mask_workaround(struct tu_cmd_buffer *cmd,
                                          struct tu_cs *cs)
{
   if (CHIP != A8XX)
      return;

   if (!tu6_a8xx_color_mask_needs_lrz_workaround(cmd))
      return;

   cmd->state.lrz.valid = true;
   cmd->state.lrz.prev_direction = TU_LRZ_UNKNOWN;

   tu_cs_emit_pkt4(cs, REG_A6XX_GRAS_LRZ_CNTL, 1);
   tu_cs_emit(cs, cmd->state.lrz.gras_lrz_cntl | A6XX_GRAS_LRZ_CNTL_FORCE_ON);

   tu_cs_emit_pkt4(cs, REG_A6XX_RB_LRZ_CNTL, 1);
   tu_cs_emit(cs, cmd->state.lrz.rb_lrz_cntl | A6XX_RB_LRZ_CNTL_FORCE_ON);
}

template <chip CHIP>
static void
tu6_disable_lrz_via_depth_view(struct tu_cmd_buffer *cmd,
                               struct tu_cs *cs)
{
   /* Note: if we disable LRZ here, then LRZ is reapplied by
    * tu6_emit_lrz() and tu6_disable_lrz_via_depth_view() at each
    * RB_DEPTH_CNTL emission.  So it is a useless and even harmful
    * in case of self-dependencies.
    */
   if (cmd->state.pass->has_zs_self_dep)
      return;

   cmd->state.dirty |= TU_CMD_DIRTY_LRZ;
   cmd->state.lrz.valid = false;

   tu6_emit_event_write<CHIP>(cmd, cs, FD_LRZ_DEPTH_VIEW);

   /* Make sure that the disable takes effect if a draw follows. */
   cmd->state.dirty |= TU_CMD_DIRTY_LRZ;
}"#;
    replace_once_warn(path, old2, new2, "added A8xx LRZ workaround emitter");

    let old3 = r#"   tu6_disable_lrz_via_depth_view<CHIP>(cmd, cs);
}"#;
    let new3 = r#"   tu6_disable_lrz_via_depth_view<CHIP>(cmd, cs);
   tu6_a8xx_apply_lrz_color_mask_workaround<CHIP>(cmd, cs);
}"#;
    // only first occurrence
    replace_once_warn(path, old3, new3, "hooked A8xx LRZ workaround into depth prepass");
}

fn cmd_a8xx_resolve_cr_cntl() {
    let path = "src/freedreno/vulkan/tu_clear_blit.cc";
    if !exists(path) {
        eprintln!("  WARNING: {path} missing - skipping A8xx resolve CNTL patch");
        return;
    }
    let old = r#"      tu_cs_emit_regs(cs, A7XX_SP_PS_2D_SRC_INFO(
                             .color_format = fmt,
                             .tile_mode = TILE6_LINEAR,
                             .srgb = vk_format_is_srgb(src->vk_format),
                             .samples = samples,
                             .samples_average = !vk_format_is_int(src->vk_format) &&
                                                !vk_format_is_depth_or_stencil(src->vk_format),
                             .unk22 = 1,
                             .unk24 = !vk_format_is_int(src->vk_format),
                          ));
      tu_cs_emit_regs(cs, A7XX_SP_PS_2D_SRC_SIZE(
                             .width = src->vk.extent.width,
                             .height = src->vk.extent.height,
                             /* This is only used for 3D blits, but the driver sets it
                              * to this for 2D blits too
                              */
                             .depth = 1,
                          ));"#;
    let new = r#"      tu_cs_emit_regs(cs, A7XX_SP_PS_2D_SRC_INFO(
                             .color_format = fmt,
                             .tile_mode = TILE6_LINEAR,
                             .srgb = vk_format_is_srgb(src->vk_format),
                             .samples = samples,
                             .samples_average = !vk_format_is_int(src->vk_format) &&
                                                !vk_format_is_depth_or_stencil(src->vk_format),
                             .unk22 = 1,
                             .unk24 = !vk_format_is_int(src->vk_format),
                          ));
      if (CHIP == A8XX) {
         /* A8xx blit/resolve path needs A8XX_GRAS_2D_RESOLVE_CNTL_* programmed.
          * Upstream a7xx tuples do not encode this for linear 2D resolves.
          * Mirrors turnip-build-tools a8xx blit fix for resolve path.
          */
         tu_cs_emit_regs(cs, A8XX_GRAS_2D_RESOLVE_CNTL_1(.color_format = fmt));
         tu_cs_emit_regs(cs, A8XX_GRAS_2D_RESOLVE_CNTL_2());
         tu_cs_emit_regs(cs, A8XX_RB_2D_RESOLVE_CNTL_1(.color_format = fmt));
         tu_cs_emit_regs(cs, A8XX_RB_2D_RESOLVE_CNTL_2());
      }
      tu_cs_emit_regs(cs, A7XX_SP_PS_2D_SRC_SIZE(
                             .width = src->vk.extent.width,
                             .height = src->vk.extent.height,
                             /* This is only used for 3D blits, but the driver sets it
                              * to this for 2D blits too
                              */
                             .depth = 1,
                          ));"#;
    let mut text = read(path);
    if text.contains("A8XX_GRAS_2D_RESOLVE_CNTL_1(.color_format = fmt)") {
        println!("{path}: A8xx resolve CNTL for 2D blit path already present");
        return;
    }
    if !text.contains(old) {
        eprintln!("  WARNING: {path}: anchor missing for A8xx resolve CNTL 2D blit path; skipping");
        return;
    }
    text = text.replacen(old, new, 1);
    write(path, &text);
    println!("{path}: added A8xx resolve CNTL for 2D blit path");
}

fn cmd_apply_a8xx_cat4_rpt() {
    // Upstream moved/renamed this file across Mesa versions; try known locations.
    let candidates = ["src/freedreno/ir3/ir3_compiler_nir.cc", "src/freedreno/ir3/ir3_compiler_nir.c"];
    let path = candidates.iter().copied().find(|p| exists(p));
    let Some(path) = path else {
        eprintln!("  WARNING: ir3_compiler_nir.c/.cc not found; skipping A8xx cat4/rpt lowering patch");
        return;
    };
    let old = r#"      if ((nir->info.stage == MESA_SHADER_TASK ||
           nir->info.stage == MESA_SHADER_MESH) &&
          !nir->info.cs.workgroup_size_variable &&
          block->stage == MESA_SHADER_COMPUTE) {
         block->local_size[0] = nir->info.workgroup_size[0];
         block->local_size[1] = nir->info.workgroup_size[1];
         block->local_size[2] = nir->info.workgroup_size[2];
         block->local_size_variable = false;
      }
   }"#;
    let new = r#"      if ((nir->info.stage == MESA_SHADER_TASK ||
           nir->info.stage == MESA_SHADER_MESH) &&
          !nir->info.cs.workgroup_size_variable &&
          block->stage == MESA_SHADER_COMPUTE) {
         block->local_size[0] = nir->info.workgroup_size[0];
         block->local_size[1] = nir->info.workgroup_size[1];
         block->local_size[2] = nir->info.workgroup_size[2];
         block->local_size_variable = false;
      }

      /* A8xx: avoid switch-table (CAT4 absneg.gtot) lowering. */
      if (compiler->gen >= 8)
         NIR_PASS(_, nir, nir_lower_indirect_derefs, nir_var_function_temp, UINT32_MAX);
   }"#;
    let mut text = read(path);
    if text.contains("avoid switch-table (CAT4 absneg.gtot) lowering") {
        println!("{path}: A8xx cat4/rpt IR3 lowering already present");
        return;
    }
    if !text.contains(old) {
        eprintln!("  WARNING: {path}: anchor missing for A8xx cat4/rpt lowering; skipping");
        return;
    }
    text = text.replacen(old, new, 1);
    write(path, &text);
    println!("{path}: added A8xx cat4/rpt IR3 lowering");
}

fn cmd_restore_gen8_profiles() {
    let fd6 = "src/freedreno/common/fd6_gmem_cache.h";
    let a8xx = "src/freedreno/common/a8xx_gmem_cache.h";

    if exists(fd6) {
        let mut text = read(fd6);
        let replacement_a8xx = r#"__exclusive_cache_access
static inline struct gmem_layout
get_gmem_layout(const struct fd_dev_info *info, const struct gmem_config *config,
                bool gmem, uint32_t num_views, uint32_t gmem_alignw,
                uint32_t gmem_alignh, bool has_zs, bool zs_double_buffer,
                uint32_t *minx, uint32_t *miny, uint32_t width, uint32_t height)
{
   if (info->chip >= 8) {
      return a8xx_get_gmem_layout(info, config, gmem, num_views,
                                  gmem_alignw, gmem_alignh,
                                  has_zs, zs_double_buffer,
                                  minx, miny, width, height);
   } else {
      return a6xx_get_gmem_layout(info, config, gmem, num_views,
                                  gmem_alignw, gmem_alignh,
                                  has_zs, zs_double_buffer,
                                  minx, miny, width, height);
   }
}"#;
        let old_form = "static inline struct gmem_layout\nget_gmem_layout(const struct fd_dev_info *info, const struct gmem_config *config,";
        if !text.contains(replacement_a8xx) {
            if let Some(start) = text.find("__exclusive_cache_access\nstatic inline struct gmem_layout\nget_gmem_layout(") {
                let old_direct = r#"__exclusive_cache_access
static inline struct gmem_layout
get_gmem_layout(const struct fd_dev_info *info, const struct gmem_config *config,
                bool gmem, uint32_t num_views, uint32_t gmem_alignw,
                uint32_t gmem_alignh, bool has_zs, bool zs_double_buffer,
                uint32_t *minx, uint32_t *miny, uint32_t width, uint32_t height)
{
   /* clang-format off */
   if (info->chip >= 8) {
      return a8xx_get_gmem_layout(info, config, gmem, num_views,
                                  gmem_alignw, gmem_alignh,
                                  has_zs, zs_double_buffer,
                                  minx, miny, width, height);
   } else {
      return a6xx_get_gmem_layout(info, config, gmem, num_views,
                                  gmem_alignw, gmem_alignh,
                                  has_zs, zs_double_buffer,
                                  minx, miny, width, height);
   }
   /* clang-format on */
}"#;
                if text.contains(old_direct) {
                    text = text.replacen(old_direct, replacement_a8xx, 1);
                    write(fd6, &text);
                    println!("{fd6}: restored chip >= 8 A8xx GMEM dispatch");
                } else if text.contains(old_form) {
                    let mut depth = 0i32;
                    let mut end = None;
                    let mut saw_open = false;
                    let bytes = text[start..].as_bytes();
                    let mut i = 0usize;
                    while i < bytes.len() {
                        if bytes[i] == b'{' { depth += 1; saw_open = true; }
                        else if bytes[i] == b'}' { depth -= 1; if saw_open && depth == 0 { end = Some(start + i + 1); break; } }
                        i += 1;
                    }
                    let end = end.unwrap_or_else(|| die(format!("{fd6}: cannot bound get_gmem_layout")));
                    text.replace_range(start..end, replacement_a8xx);
                    write(fd6, &text);
                    println!("{fd6}: restored chip >= 8 A8xx GMEM dispatch (generic)");
                } else {
                    die(format!("{fd6}: anchor missing for GMEM dispatch"));
                }
            } else if text.contains(old_form) {
                die(format!("{fd6}: unexpected get_gmem_layout layout"));
            } else if text.contains("if (info->chip == 8)") || text.contains("chip >= 8") {
                println!("{fd6}: Gen8 GMEM handling already present upstream");
            } else {
                eprintln!("  WARNING: {fd6}: no known GMEM dispatch anchor; skipping");
            }
        } else {
            println!("{fd6}: chip >= 8 GMEM dispatch already present");
        }
    } else {
        eprintln!("  WARNING: {fd6} missing - skipping GMEM dispatch");
    }

    if exists(a8xx) {
        let mut a8 = read(a8xx);
        let old_a8 = r#"      .ccu_cntl_gmem_2d = A8XX_CCU_GMEM_FAST_CLEAR_DEPTH_ENABLE,
      .per_ccu_depth_cache_size = 4 * 64 * 1024,
      .per_ccu_color_cache_size = 128 * 1024,
      .depth_gmem_stride = 128 * 256,
      .gmem_fast_clear_size = 256,
      .concurrent_resolves = true,
   },
};"#;
        let new_a8 = r#"      .ccu_cntl_gmem_2d = A8XX_CCU_GMEM_FAST_CLEAR_DEPTH_ENABLE,
      .per_ccu_depth_cache_size = 4 * 64 * 1024,
      .per_ccu_color_cache_size = 128 * 1024,
      .depth_gmem_stride = 128 * 256,
      .gmem_fast_clear_size = 256,
      .concurrent_resolves = true,
   },
   {
      .num_ccu = 4,
      .gmem_stride = 512,
      .ccu_cntl_gmem_2d = A8XX_CCU_GMEM_FAST_CLEAR_DEPTH_ENABLE,
      .per_ccu_depth_cache_size = 4 * 128 * 1024,
      .per_ccu_color_cache_size = 128 * 1024,
      .depth_gmem_stride = 128 * 256,
      .gmem_fast_clear_size = 256,
      .concurrent_resolves = true,
   },
   {
      .num_ccu = 2,
      .gmem_stride = 512,
      .ccu_cntl_gmem_2d = A8XX_CCU_GMEM_FAST_CLEAR_DEPTH_ENABLE,
      .per_ccu_depth_cache_size = 4 * 64 * 1024,
      .per_ccu_color_cache_size = 128 * 1024,
      .depth_gmem_stride = 128 * 256,
      .gmem_fast_clear_size = 256,
      .concurrent_resolves = true,
   },
};"#;
        if a8.contains(".num_ccu = 4,") && a8.contains(".num_ccu = 2,") && a8.contains("per_ccu_depth_cache_size = 4 * 128 * 1024") {
            println!("{a8xx}: GMEM profiles already present");
        } else if a8.contains(old_a8) {
            a8 = a8.replacen(old_a8, new_a8, 1);
            write(a8xx, &a8);
            println!("{a8xx}: restored missing 2-CCU/4-CCU GMEM profiles");
        } else {
            eprintln!("  WARNING: {a8xx}: anchor missing for GMEM profiles; skipping");
        }
    } else {
        eprintln!("  WARNING: {a8xx} missing - skipping A8xx GMEM profiles (upstream layout changed)");
    }

    // IR3 profile helpers (if anchors exist)
    let ir3c = "src/freedreno/ir3/ir3_compiler.c";
    if exists(ir3c) {
        let t = read(ir3c);
        if t.contains("ir3_get_gpu_profile") {
            println!("{ir3c}: Gen8 IR3 profile table already present");
        } else {
            let old = "const char *ir3_shader_override_path = NULL;\n\n";
            let new = "const char *ir3_shader_override_path = NULL;\n\nstruct ir3_gpu_profile\nir3_get_gpu_profile(uint32_t chip_id)\n{\n    switch (chip_id) {\n    case 0x44010000: /* Adreno 810 */\n        return (struct ir3_gpu_profile){90, 4, 4, false};\n    case 0x44030000: /* Adreno 825 */\n        return (struct ir3_gpu_profile){85, 8, 8, true};\n    case 0x44030A20: /* Adreno 829 */\n        return (struct ir3_gpu_profile){80, 10, 8, true};\n    case 0x44050001: /* Adreno 830 */\n        return (struct ir3_gpu_profile){75, 16, 12, true};\n    case 0x43050A31: /* Adreno 830 variant */\n        return (struct ir3_gpu_profile){75, 16, 12, true};\n    case 0x43050A32: /* Adreno 840 */\n        return (struct ir3_gpu_profile){70, 20, 16, true};\n    default:\n        return (struct ir3_gpu_profile){85, 8, 8, false};\n    }\n}\n\nuint32_t\nir3_effective_reg_size(struct ir3_compiler *compiler)\n{\n    struct ir3_gpu_profile profile = ir3_get_gpu_profile(compiler->dev_id->chip_id);\n    return compiler->reg_size_vec4 * profile.reg_efficiency / 100;\n}\n\n";
            if t.contains(old) { write(ir3c, &t.replacen(old, new, 1)); println!("{ir3c}: Gen8 IR3 profile table applied"); }
            else { eprintln!("  WARNING: {ir3c}: anchor absent for Gen8 IR3 profile table; skipping"); }
        }
    }
    let ir3h = "src/freedreno/ir3/ir3_compiler.h";
    if exists(ir3h) {
        let mut t = read(ir3h);
        if !t.contains("struct ir3_gpu_profile {") {
            let old = "struct ir3_compiler {\n";
            let new = "struct ir3_gpu_profile {\n    uint32_t reg_efficiency;\n    uint32_t max_sy_inflight;\n    uint32_t max_ss_inflight;\n    bool force_double_threadsize;\n};\n\nstruct ir3_compiler {\n";
            if t.contains(old) { t = t.replacen(old, new, 1); println!("{ir3h}: Gen8 IR3 profile structure applied"); } else { eprintln!("  WARNING: {ir3h}: anchor absent for profile structure"); }
        } else { println!("{ir3h}: Gen8 IR3 profile structure already present"); }
        if !t.contains("ir3_use_aggressive_const_limits") {
            let old = "\nENDC;\n";
            let new = "\n/* ========== A8XX HELPER FUNCTIONS ========== */\n\nstruct ir3_gpu_profile;\nstruct ir3_gpu_profile ir3_get_gpu_profile(uint32_t chip_id);\nuint32_t ir3_effective_reg_size(struct ir3_compiler *compiler);\n\nstatic inline bool\nir3_force_double_threadsize(struct ir3_compiler *compiler)\n{\n   if (compiler->gen >= 8) {\n      struct ir3_gpu_profile profile = ir3_get_gpu_profile(compiler->dev_id->chip_id);\n      return profile.force_double_threadsize;\n   }\n   return compiler->info->props.supports_double_threadsize;\n}\n\n/* Helper function to check if A8XX should use aggressive const limits */\nstatic inline bool\nir3_use_aggressive_const_limits(struct ir3_compiler *compiler)\n{\n   return compiler->gen >= 8;\n}\n\n/* Helper function to get optimal delay slots for current gen */\nstatic inline unsigned\nir3_get_alu_to_alu_delay(struct ir3_compiler *compiler)\n{\n   if (compiler->gen >= 8)\n      return 1;\n   if (compiler->gen >= 7)\n      return 2;\n   return 3;\n}\n\nstatic inline unsigned\nir3_get_non_alu_delay(struct ir3_compiler *compiler)\n{\n   if (compiler->gen >= 8)\n      return 4;\n   if (compiler->gen >= 7)\n      return 5;\n   return 6;\n}\n\n/* ========== END A8XX HELPER FUNCTIONS ========== */\n\nENDC;\n";
            if t.contains(old) { t = t.replacen(old, new, 1); println!("{ir3h}: Gen8 IR3 profile helpers applied"); } else { eprintln!("  WARNING: {ir3h}: anchor absent for profile helpers"); }
        } else { println!("{ir3h}: Gen8 IR3 profile helpers already present"); }
        write(ir3h, &t);
    }

    let tu = "src/freedreno/vulkan/tu_cmd_buffer.cc";
    if exists(tu) {
        let mut t = read(tu);
        let old = "   if (tu7_cb_disable_reason(disable_cb, cmd, \"disable_cb\") ||\n";
        let new = "   if (tu7_cb_disable_reason(\n          cmd->device->physical_device->info->chip == A8XX &&\n          !TU_DEBUG(FORCE_CONCURRENT_BINNING), cmd, \"A8xx concurrent binning disabled\") ||\n       tu7_cb_disable_reason(disable_cb, cmd, \"disable_cb\") ||\n";
        if t.contains("A8xx concurrent binning disabled") { println!("{tu}: A8xx concurrent binning default already present"); }
        else if t.contains(old) { t = t.replacen(old, new, 1); println!("{tu}: A8xx concurrent binning default applied"); }
        else { eprintln!("  WARNING: {tu}: anchor absent for A8xx concurrent binning default; skipping"); }

        let old2 = "       cmd_buffer->device->instance->drirc.perf.allow_concurrent_binning) {\n";
        let new2 = "       (CHIP < A8XX || TU_DEBUG(FORCE_CONCURRENT_BINNING)) &&\n       cmd_buffer->device->instance->drirc.perf.allow_concurrent_binning) {\n";
        if t.contains("(CHIP < A8XX || TU_DEBUG(FORCE_CONCURRENT_BINNING)) &&") { println!("{tu}: A8xx concurrent binning barrier guard already present"); }
        else if t.contains(old2) { t = t.replacen(old2, new2, 1); println!("{tu}: A8xx concurrent binning barrier guard applied"); }
        else { eprintln!("  WARNING: {tu}: anchor absent for A8xx concurrent binning barrier guard; skipping"); }
        write(tu, &t);
    }
}

fn cmd_fix_gralloc_flushall() {
    let path = "src/util/u_gralloc/u_gralloc_fallback.c";
    let mut content = read(path);
    let old = r#"   uint32_t gmsm = ('g' << 24) | ('m' << 16) | ('s' << 8) | 'm';
   if (hnd->handle->numInts >= 2 && hnd->handle->data[hnd->handle->numFds] == gmsm) {
      /* This UBWC flag was introduced in a5xx. */
      bool ubwc = hnd->handle->data[hnd->handle->numFds + 1] & 0x08000000;
      out->modifier = ubwc ? DRM_FORMAT_MOD_QCOM_COMPRESSED : DRM_FORMAT_MOD_LINEAR;
   }"#;
    let new = r#"   /* UBWC flag detection - bypass legacy gmsm magic check for A8XX/A840.
    * Newer Qualcomm gralloc no longer writes the 'gmsm' header.
    * Without this fix, UBWC buffers are treated as linear -> horizontal lines.
    */
   /* This UBWC flag was introduced in a5xx. */
   if (hnd->handle->numInts >= 2) {
      bool ubwc = hnd->handle->data[hnd->handle->numFds + 1] & 0x08000000;
      out->modifier = ubwc ? DRM_FORMAT_MOD_QCOM_COMPRESSED : DRM_FORMAT_MOD_LINEAR;
   }"#;
    if content.contains(new) {
        println!("  {path}: bounds-checked UBWC detection already applied");
    } else if content.contains(old) {
        content = content.replacen(old, new, 1);
        write(path, &content);
        println!("  {path}: replaced legacy gmsm guard");
    } else {
        die(format!("FATAL: {path}: unknown UBWC detection layout (upstream changed?)"));
    }
    println!("fix_gralloc_flushall: done");
}

fn cmd_add_ubwc_swapchain_usage() {
    let vk_android = "src/vulkan/runtime/vk_android.c";
    let vk_phys_dev_h = "src/vulkan/runtime/vk_physical_device.h";
    let tu_device = "src/freedreno/vulkan/tu_device.cc";

    let anchor_ahb = r#"   ahb_usage_props =
      vk_find_struct(props->pNext, ANDROID_HARDWARE_BUFFER_USAGE_ANDROID);
   if (ahb_usage_props)
      ahb_usage_props->androidHardwareBufferUsage = ahb_usage;"#;
    let new_ahb = r#"   ahb_usage_props =
      vk_find_struct(props->pNext, ANDROID_HARDWARE_BUFFER_USAGE_ANDROID);
   if (ahb_usage_props) {
      /* WN-Turnip: reaching here means the caller chained
       * VkAndroidHardwareBufferUsageANDROID on the output, i.e. it is asking
       * what to ALLOCATE with - the Android loader sizing up a swapchain
       * buffer. Import-validation paths never chain it, so they keep the
       * unmodified requirement and can still accept linear buffers.
       *
       * Skipped when CPU access is implied: gralloc cannot hand back a
       * CPU-mappable compressed buffer. That guard also covers an explicit
       * VK_IMAGE_COMPRESSION_DISABLED_EXT, which vk_image_info_to_ahb_usage()
       * expresses by adding CPU_WRITE_RARELY.
       */
      uint64_t wn_ahb_usage = ahb_usage;

      if (!(wn_ahb_usage & (AHARDWAREBUFFER_USAGE_CPU_READ_MASK |
                            AHARDWAREBUFFER_USAGE_CPU_WRITE_MASK)))
         wn_ahb_usage |= pdevice->ahb_vendor_usage_compressed;

      ahb_usage_props->androidHardwareBufferUsage = wn_ahb_usage;
   }"#;

    let anchor_pdev = r#"   const struct vk_pipeline_cache_object_ops *const *pipeline_cache_import_ops;
};"#;
    let new_pdev = r#"   const struct vk_pipeline_cache_object_ops *const *pipeline_cache_import_ops;

   /** Vendor AHardwareBuffer usage bit requesting a compressed allocation
    *
    * Meaningful only to the platform gralloc. Zero if the driver has none, in
    * which case nothing is added to the usage handed to the Android loader.
    */
   uint64_t ahb_vendor_usage_compressed;
};"#;

    let anchor_tu = r#"   device->vk.supported_sync_types = device->sync_types;"#;
    let new_tu = r#"   device->vk.supported_sync_types = device->sync_types;

   /* Qualcomm gralloc reads this from AIDL BufferUsage's VENDOR_MASK (bits
    * 28-31) as "allocate UBWC-compressed". Confirmed on a840: every buffer
    * carrying it is reported compressed and is sized with a metadata plane.
    */
   if (device->info->chip == A8XX)
      device->vk.ahb_vendor_usage_compressed = 0x10000000ull;"#;

    let our_marker = "/** Vendor AHardwareBuffer usage bit requesting a compressed allocation";
    let field_name = "ahb_vendor_usage_compressed";

    if exists(vk_phys_dev_h) {
        let pdev_h = read(vk_phys_dev_h);
        if pdev_h.contains(field_name) && !pdev_h.contains(our_marker) {
            println!("  upstream now provides its own vendor AHB usage field - anchor absent / upstream absorbed, skipping");
            println!("add_ubwc_swapchain_usage: done");
            return;
        }
    }

    let mut failed = false;
    let r1 = replace_once_soft(vk_android, anchor_ahb, new_ahb, "vendor UBWC bit on the AHB usage answer");
    let r2 = replace_once_soft(vk_phys_dev_h, anchor_pdev, new_pdev, "vk_physical_device vendor-usage field");
    let r3 = replace_once_soft(tu_device, anchor_tu, new_tu, "turnip sets the vendor usage bit");
    // replace_once_soft already warns but doesn't fail hard; check required anchors
    // if any of the files existed but anchor missing and not applied, treat as failure
    for (path, _old, new_s, what) in [
        (vk_android, anchor_ahb, new_ahb, "vendor UBWC bit on the AHB usage answer"),
        (vk_phys_dev_h, anchor_pdev, new_pdev, "vk_physical_device vendor-usage field"),
        (tu_device, anchor_tu, new_tu, "turnip sets the vendor usage bit"),
    ] {
        if exists(path) {
            let c = read(path);
            if !c.contains(new_s) { eprintln!("  FATAL: {path}: missing after edit for {what}"); failed = true; }
        } else { failed = true; }
    }
    let _ = (r1,r2,r3);
    if failed {
        eprintln!("  FATAL: a required anchor was missing - the UBWC swapchain fix would silently not be in this build");
        std::process::exit(1);
    }
    println!("add_ubwc_swapchain_usage: done");
}

fn copy_file(src: &Path, dst: &Path) {
    if let Some(parent) = dst.parent() { fs::create_dir_all(parent).unwrap_or_else(|e| die(format!("mkdir {}: {e}", parent.display()))); }
    fs::copy(src, dst).unwrap_or_else(|e| die(format!("copy {} -> {}: {e}", src.display(), dst.display())));
}

fn cmd_add_aimapper_gralloc() {
    let repo_root = std::env::var("CLARUST_REPO_ROOT").unwrap_or_else(|_| ".".to_string());
    let src = PathBuf::from(&repo_root).join("patches/android/aimapper/u_gralloc_aimapper.c");
    let gralloc_dir = Path::new("src/util/u_gralloc");
    let dst = gralloc_dir.join("u_gralloc_aimapper.c");
    let mut failed = false;

    if !gralloc_dir.is_dir() {
        eprintln!("  WARNING: {} missing - skipping source drop", gralloc_dir.display());
        failed = true;
    } else if dst.exists() {
        println!("  {}: source already present", dst.display());
    } else if !src.exists() {
        eprintln!("  WARNING: {} missing - cannot add aimapper backend", src.display());
        failed = true;
    } else {
        copy_file(&src, &dst);
        println!("  {}: source installed", dst.display());
    }

    // meson: support both old (src/util/meson.build) and new (src/util/u_gralloc/meson.build) layouts
    let meson_old = "src/util/meson.build";
    let old_m = "if with_platform_android and get_option('platform-sdk-version') >= 26\n  files_mesa_util += files('u_gralloc/u_gralloc.c', 'u_gralloc/u_gralloc_fallback.c')\n  if dep_android_ui.found()\n    files_mesa_util += files('u_gralloc/u_gralloc_qcom.c')\n  elif dep_android_mapper4.found()\n    files_mesa_util += files('u_gralloc/u_gralloc_cros.c', 'u_gralloc/u_gralloc_cros_api.c')\n  endif\n  c_args_mesa_util += '-DUSE_IMAPPER=1'\nendif";
    let new_m = "if with_platform_android and get_option('platform-sdk-version') >= 26\n  files_mesa_util += files('u_gralloc/u_gralloc.c', 'u_gralloc/u_gralloc_fallback.c')\n  if dep_android_ui.found()\n    files_mesa_util += files('u_gralloc/u_gralloc_qcom.c')\n  elif dep_android_mapper4.found()\n    files_mesa_util += files('u_gralloc/u_gralloc_cros.c', 'u_gralloc/u_gralloc_cros_api.c')\n  else\n    files_mesa_util += files('u_gralloc/u_gralloc_aimapper.c')\n  endif\n  c_args_mesa_util += '-DUSE_IMAPPER=1'\nendif";
    let meson_new = "src/util/u_gralloc/meson.build";
    let mut meson_handled = false;
    if exists(meson_new) {
        let t = read(meson_new);
        let old_n = "  'u_gralloc_qcom.c',\n)";
        let new_n = "  'u_gralloc_qcom.c',\n  'u_gralloc_aimapper.c',\n)";
        if t.contains("'u_gralloc_aimapper.c'") {
            println!("  {meson_new}: aimapper source already present");
            meson_handled = true;
        } else if t.contains(old_n) {
            write(meson_new, &t.replacen(old_n, new_n, 1));
            println!("  {meson_new}: aimapper source added");
            meson_handled = true;
        } else {
            eprintln!("  WARNING: {meson_new}: anchor absent for aimapper source - upstream refactored? skipping");
        }
    }
    if !meson_handled && exists(meson_old) {
        let t = read(meson_old);
        if t.contains(new_m) || t.contains("u_gralloc/u_gralloc_aimapper.c") {
            println!("  {meson_old}: aimapper build block already applied");
            meson_handled = true;
        } else if t.contains(old_m) {
            write(meson_old, &t.replacen(old_m, new_m, 1));
            println!("  {meson_old}: aimapper build block applied");
            meson_handled = true;
        } else {
            eprintln!("  WARNING: {meson_old}: anchor absent for aimapper build block - upstream refactored? skipping");
        }
    }
    if !meson_handled { failed = true; }

    // u_gralloc.h enum
    let h = "src/util/u_gralloc/u_gralloc.h";
    if exists(h) {
        let t = read(h);
        if t.contains("U_GRALLOC_TYPE_AIMAPPER") {
            println!("  {h}: enum already applied");
        } else {
            let old_h = "   U_GRALLOC_TYPE_QCOM,\n   U_GRALLOC_TYPE_FALLBACK,";
            let new_h = "   U_GRALLOC_TYPE_QCOM,\n   U_GRALLOC_TYPE_AIMAPPER,\n   U_GRALLOC_TYPE_FALLBACK,";
            if t.contains(old_h) {
                write(h, &t.replacen(old_h, new_h, 1));
                println!("  {h}: enum applied");
            } else {
                eprintln!("  WARNING: {h}: anchor absent for enum - upstream refactored? skipping");
                failed = true;
            }
        }
    } else {
        eprintln!("  WARNING: {h} missing - skipping enum");
        failed = true;
    }

    // u_gralloc_internal.h prototype
    let ih = "src/util/u_gralloc/u_gralloc_internal.h";
    if exists(ih) {
        let t = read(ih);
        if t.contains("u_gralloc_aimapper_create") {
            println!("  {ih}: prototype already applied");
        } else {
            let old_ih = "extern struct u_gralloc *u_gralloc_qcom_create(void);";
            let new_ih = "extern struct u_gralloc *u_gralloc_aimapper_create(void);\nextern struct u_gralloc *u_gralloc_qcom_create(void);";
            if t.contains(old_ih) {
                write(ih, &t.replacen(old_ih, new_ih, 1));
                println!("  {ih}: prototype applied");
            } else {
                eprintln!("  WARNING: {ih}: anchor absent for prototype - upstream refactored? skipping");
                failed = true;
            }
        }
    } else {
        eprintln!("  WARNING: {ih} missing - skipping prototype");
        failed = true;
    }

    // u_gralloc.c wiring (new table layout or old switch layout)
    let c = "src/util/u_gralloc/u_gralloc.c";
    if exists(c) {
        let mut t = read(c);
        let mut wired = t.contains("u_gralloc_aimapper_create()");
        if wired {
            println!("  {c}: factory/table already applied");
        } else {
            let old_tbl = "   {.type = U_GRALLOC_TYPE_LIBDRM, .create = u_gralloc_libdrm_create},";
            let new_tbl = "   {.type = U_GRALLOC_TYPE_AIMAPPER, .create = u_gralloc_aimapper_create},\n   {.type = U_GRALLOC_TYPE_LIBDRM, .create = u_gralloc_libdrm_create},";
            let old_tbl2 = "   {.type = U_GRALLOC_TYPE_QCOM, .create = u_gralloc_qcom_create},"; 
            let new_tbl2 = "   {.type = U_GRALLOC_TYPE_AIMAPPER, .create = u_gralloc_aimapper_create},\n   {.type = U_GRALLOC_TYPE_QCOM, .create = u_gralloc_qcom_create},";
            let old_sw = "   case U_GRALLOC_TYPE_QCOM:\n#ifdef USE_IMAPPER\n      gralloc = u_gralloc_qcom_create();\n#endif\n      break;\n   case U_GRALLOC_TYPE_FALLBACK:";
            let new_sw = "   case U_GRALLOC_TYPE_QCOM:\n#ifdef USE_IMAPPER\n      gralloc = u_gralloc_qcom_create();\n#endif\n      break;\n   case U_GRALLOC_TYPE_AIMAPPER:\n#ifdef USE_IMAPPER\n      gralloc = u_gralloc_aimapper_create();\n#endif\n      break;\n   case U_GRALLOC_TYPE_FALLBACK:";
            let old_sw2 = "      case U_GRALLOC_TYPE_FALLBACK:\n         grallocs[num_grallocs] = u_gralloc_fallback_create();\n         break;\n      }\n      gralloc_types[num_grallocs] = type;";
            let new_sw2 = "      case U_GRALLOC_TYPE_FALLBACK:\n         grallocs[num_grallocs] = u_gralloc_fallback_create();\n         break;\n      case U_GRALLOC_TYPE_AIMAPPER:\n         grallocs[num_grallocs] = u_gralloc_aimapper_create();\n         break;\n      }\n      gralloc_types[num_grallocs] = type;";
            if t.contains(old_tbl) {
                t = t.replacen(old_tbl, new_tbl, 1);
                write(c, &t);
                println!("  {c}: table wiring applied");
                wired = true;
            } else if t.contains(old_tbl2) {
                t = t.replacen(old_tbl2, new_tbl2, 1);
                write(c, &t);
                println!("  {c}: table wiring applied");
                wired = true;
            } else if t.contains(old_sw) {
                t = t.replacen(old_sw, new_sw, 1);
                if t.contains(old_sw2) { t = t.replacen(old_sw2, new_sw2, 1); }
                write(c, &t);
                println!("  {c}: switch wiring applied");
                wired = true;
            } else {
                eprintln!("  WARNING: {c}: anchor absent for aimapper wiring - upstream refactored? skipping");
            }
        }
        if !wired { failed = true; }
    } else {
        eprintln!("  WARNING: {c} missing - skipping wiring");
        failed = true;
    }

    if failed {
        eprintln!("  FATAL: aimapper gralloc backend was NOT fully applied - the build would silently fall back to the broken fallback gralloc");
        std::process::exit(1);
    }
    println!("add_aimapper_gralloc: done");
}

fn cmd_apply_a8xx_gpus() {
    let devices = "src/freedreno/common/freedreno_devices.py";
    let mut content = read(devices);
    let mut changes: Vec<String> = Vec::new();

    // A810
    let a810_locate = "GPUId(chip_id=0xffff44010000";
    let a810_old_gpuid = "       GPUId(chip_id=0xffff44010000, name=\"Adreno (TM) 810\"),\n";
    let a810_new_gpuid = "       GPUId(chip_id=0x44010000, name=\"Adreno (TM) 810\"),\n       GPUId(chip_id=0xffff44010000, name=\"Adreno (TM) 810\"),\n";
    let a810_old_props = "[a7xx_base, a7xx_gen3, a8xx_base, a8xx_gen1, a8xx_vpc_cache_sm, GPUProps(\n            # This is possibly also needed for a830 (and all of a8xx),\n            # move to a8xx_base if confirmed needed for a830.\n            has_fs_tex_prefetch = False,\n        )]";
    let a810_new_props = "[a7xx_base, a7xx_gen3, a8xx_base, a8xx_gen1, a8xx_vpc_cache_sm, GPUProps(\n            # This is possibly also needed for a830 (and all of a8xx),\n            # move to a8xx_base if confirmed needed for a830.\n            has_fs_tex_prefetch = False,\n            disable_gmem = True,\n        )]";

    if !content.contains(a810_locate) {
        eprintln!("  WARNING: upstream A810 entry not found; skipping A810 modifications");
    } else {
        if !content.contains("GPUId(chip_id=0x44010000") {
            if content.contains(a810_old_gpuid) {
                content = content.replacen(a810_old_gpuid, a810_new_gpuid, 1);
                changes.push("added speedbin chip_id 0x44010000 to A810 entry".into());
            } else {
                eprintln!("  WARNING: A810 GPUId anchor missed");
            }
        }
        let a810_idx = content.find(a810_locate).unwrap();
        let window_end = (a810_idx + 1200).min(content.len());
        let window = &content[a810_idx..window_end];
        if window.contains("disable_gmem = True,") {
            println!("  A810 disable_gmem already present");
        } else if content.contains(a810_old_props) {
            content = content.replacen(a810_old_props, a810_new_props, 1);
            changes.push("injected disable_gmem=True into A810 GPUProps".into());
        } else {
            eprintln!("  WARNING: A810 inline GPUProps anchor missed");
        }
    }

    // A829
    let a829_locate = "GPUId(chip_id=0x44030a20";
    let a829_old_gpuid = "        GPUId(chip_id=0x44030a20, name=\"Adreno (TM) 829\"), # KGSL\n";
    let a829_new_gpuid = "        GPUId(chip_id=0x44030A00, name=\"Adreno (TM) 829\"), # KGSL\n        GPUId(chip_id=0xffff44030A00, name=\"Adreno (TM) 829\"), # KGSL fallback\n        GPUId(chip_id=0x44030a20, name=\"Adreno (TM) 829\"), # KGSL\n";
    let a829_old_props = "[a7xx_base, a7xx_gen3, a8xx_base, a8xx_gen2, a8xx_vpc_cache_med,\n         GPUProps(\n            shading_rate_matches_vk = True,  # TODO confirm this\n         )]";
    let a829_new_props = "[a7xx_base, a7xx_gen3, a8xx_base, a8xx_gen2, a8xx_vpc_cache_med,\n         GPUProps(\n            shading_rate_matches_vk = True,  # TODO confirm this\n            disable_gmem = True,\n         )]";

    if !content.contains(a829_locate) {
        eprintln!("  WARNING: upstream A829 entry not found; skipping A829 modifications");
    } else {
        if !content.contains("GPUId(chip_id=0x44030A00") {
            if content.contains(a829_old_gpuid) {
                content = content.replacen(a829_old_gpuid, a829_new_gpuid, 1);
                changes.push("added KGSL chip_ids 0x44030A00 / 0xffff44030A00 to A829 entry".into());
            } else {
                eprintln!("  WARNING: A829 GPUId anchor missed");
            }
        }
        let a829_idx = content.find(a829_locate).unwrap();
        let window_end = (a829_idx + 1200).min(content.len());
        let window = &content[a829_idx..window_end];
        if window.contains("disable_gmem = True,") {
            println!("  A829 disable_gmem already present");
        } else if content.contains(a829_old_props) {
            content = content.replacen(a829_old_props, a829_new_props, 1);
            changes.push("injected disable_gmem=True into A829 GPUProps".into());
        } else {
            eprintln!("  WARNING: A829 inline GPUProps anchor missed");
        }
    }

    // A825
    let a825_block = r#"

add_gpus([
        GPUId(chip_id=0x44030000, name="Adreno (TM) 825"), # KGSL
        GPUId(chip_id=0xffff44030000, name="Adreno (TM) 825"),
    ], A6xxGPUInfo(
        CHIP.A8XX,
        [a7xx_base, a7xx_gen3, a8xx_base, a8xx_gen1, a8xx_vpc_cache_med],
        gmem_size = 2432 * 1024,
        num_ccu = 4,
        num_slices = 2,
        tile_align_w = 64,
        tile_align_h = 32,
        tile_max_w = 16384,
        tile_max_h = 16384,
        num_vsc_pipes = 32,
        cs_shared_mem_size = 32 * 1024,
        wave_granularity = 2,
        fibers_per_sp = 64 * 2 * 32,
        raw_magic_regs = a8xx_base_raw_magic_regs,
    ))
"#;
    let has_825_0 = content.to_lowercase().contains("gpuid(chip_id=0x44030000");
    let has_825_f = content.to_lowercase().contains("gpuid(chip_id=0xffff44030000");
    if has_825_0 || has_825_f {
        if has_825_0 && has_825_f {
            println!("  A825 entry already present, skipping");
        } else {
            // add missing alias near the existing one
            if has_825_0 && !has_825_f {
                let needle = "GPUId(chip_id=0x44030000";
                if let Some(pos) = content.find(needle) {
                    let line_start = content[..pos].rfind('\n').map(|i| i+1).unwrap_or(0);
                    let indent = &content[line_start..pos];
                    let ins = format!("{indent}GPUId(chip_id=0xffff44030000, name=\"Adreno (TM) 825\"),\n");
                    content.insert_str(line_start, &ins);
                    changes.push("added missing A825 KGSL alias".into());
                }
            } else if has_825_f && !has_825_0 {
                let needle = "GPUId(chip_id=0xffff44030000";
                if let Some(pos) = content.find(needle) {
                    let line_start = content[..pos].rfind('\n').map(|i| i+1).unwrap_or(0);
                    let indent = &content[line_start..pos];
                    let ins = format!("{indent}GPUId(chip_id=0x44030000, name=\"Adreno (TM) 825\"), # KGSL\n");
                    content.insert_str(line_start, &ins);
                    changes.push("added missing A825 KGSL alias".into());
                }
            }
        }
    } else if content.contains("name=\"FD825\"") || content.contains("name=\"Adreno (TM) 825\"") {
        println!("  A825 entry already present, skipping");
    } else {
        let a810_idx = content.find(a810_locate);
        if a810_idx.is_none() { eprintln!("  WARNING: cannot locate A810 anchor for A825 insertion"); }
        else {
            let a810_idx = a810_idx.unwrap();
            let end_anchor = "        raw_magic_regs = a8xx_base_raw_magic_regs,\n    ))\n";
            if let Some(rel) = content[a810_idx..].find(end_anchor) {
                let insert_at = a810_idx + rel + end_anchor.len();
                content.insert_str(insert_at, a825_block);
                changes.push("inserted A825 entry after A810".into());
            } else {
                eprintln!("  WARNING: cannot locate A810 close-paren for A825 insertion");
            }
        }
    }

    if !changes.is_empty() {
        write(devices, &content);
        println!("  Applied {} change(s) to {devices}:", changes.len());
        for c in &changes { println!("    + {c}"); }
    } else {
        println!("  No changes needed in {devices} (already patched or anchors absent)");
    }
    println!("apply_a8xx_gpus: done");
}

fn cmd_validate_freedreno_devices() {
    let path = "src/freedreno/common/freedreno_devices.py";
    let text = read(path);
    // Basic structural checks: braces/brackets/parens balance and key tokens present.
    let mut stack: Vec<char> = Vec::new();
    for (i, ch) in text.chars().enumerate() {
        match ch {
            '(' | '[' | '{' => stack.push(ch),
            ')' => { if stack.pop() != Some('(') { die(format!("{path}: unmatched ')' at byte offset {i}")); } }
            ']' => { if stack.pop() != Some('[') { die(format!("{path}: unmatched ']' at byte offset {i}")); } }
            '}' => { if stack.pop() != Some('{') { die(format!("{path}: unmatched '}}' at byte offset {i}")); } }
            _ => {}
        }
    }
    if !stack.is_empty() { die(format!("{path}: unclosed delimiters: {}", stack.len())); }
    for needle in ["a6xx_gen1 =", "a7xx_gen3 =", "A8XX"] {
        if !text.contains(needle) { die(format!("{path}: missing expected token {needle}")); }
    }
    println!("{path}: basic structure OK");
}

fn cmd_apply_a7xx_gen1_quirks() {
    let path = "src/freedreno/common/freedreno_devices.py";
    let mut content = read(path);

    let a730_old = r#"add_gpus([
        GPUId(730), # KGSL, no speedbin data
        GPUId(chip_id=0x07030001, name="FD730"), # KGSL, no speedbin data
        GPUId(chip_id=0xffff07030001, name="FD730"), # Default no-speedbin fallback
    ], A6xxGPUInfo(
        CHIP.A7XX,
        [a7xx_base, a7xx_730, A6xxProps(gmem_vpc_attr_max = 131072,
                                        sysmem_vpc_attr_max = 131072,
                                        gmem_vpc_color_max = 131072,
                                        sysmem_vpc_color_max = 131072,
                                        gmem_vpc_depth_max = 131072,
                                        sysmem_vpc_depth_max = 131072,
                                        )],
        num_ccu = 4,
        tile_align_w = 96,
        tile_align_h = 32,
        num_vsc_pipes = 32,
        cs_shared_mem_size = 32 * 1024,
        wave_granularity = 2,
        fibers_per_sp = 128 * 2 * 16,
        threadsize_base = 16,
        max_sets = 8,
    ))"#;
    let a730_new = r#"add_gpus([
        GPUId(730), # KGSL, no speedbin data
        GPUId(chip_id=0x07030001, name="FD730"), # KGSL, no speedbin data
        GPUId(chip_id=0xffff07030001, name="FD730"), # Default no-speedbin fallback
    ], A6xxGPUInfo(
        CHIP.A7XX,
        [a7xx_base, a7xx_730, A6xxProps(gmem_vpc_attr_max = 131072,
                                        sysmem_vpc_attr_max = 131072,
                                        gmem_vpc_color_max = 131072,
                                        sysmem_vpc_color_max = 131072,
                                        gmem_vpc_depth_max = 131072,
                                        sysmem_vpc_depth_max = 131072,
                                        )],
        num_ccu = 4,
        tile_align_w = 96,
        tile_align_h = 32,
        num_vsc_pipes = 32,
        cs_shared_mem_size = 32 * 1024,
        wave_granularity = 2,
        fibers_per_sp = 128 * 2 * 16,
        threadsize_base = 16,
        max_sets = 8,
        # Enable a6xx (gen1) linear filtering for YUV formats.  OneUI a7xx
        # Gen1 (SM8550 / S23) fails some VK CTS image_layout subtests when
        # the feature is left at the a7xx_base default (False).  a740 sets
        # True (see that entry for rationale); gen1 follows the same path.
        # Conservative: only the linear_filter flag is flipped.
        supports_yuv_8_8_linear_filtering = True,
    ))"#;

    let a740_old = r#"a740_quirks = A6xxProps(
        has_event_write_sample_count = False,
        supports_double_threadsize = False,
        # This is a HW workaround for a bug in HW. The bug was fixed in a750, but
        # it looks like the workaround is also needed there.
        storage_8bit = False,

        # TODO: These are a workaround for a hang on A740. It is unclear what the
        # corrent max is but 262144 is low enough to avoid hangs and high enough
        # to not have a significant impact on perf.
        gmem_vpc_attr_max = 262144,
        sysmem_vpc_attr_max = 262144,
        gmem_vpc_color_max = 262144,
        sysmem_vpc_color_max = 262144,
        gmem_vpc_depth_max = 262144,
        sysmem_vpc_depth_max = 262144,

        # A740 has a bug where it only copies the first value of a VPC-variant
        # register. This means that all VPC-varaint registers will not work
        # correctly. This covers:
        # - UBWC texture mipmap levels (lowering is now unconditionally enabled
        #   on a7xx for simplicity, so no prop for this)
        # - The workaround for reading an array texture with a non-constant
        #   index. Theoretically if the array stride is the same across miplevels
        #   the bug won't show up, but I haven't been able to reproduce this with
        #   our current lowering, so we have to fall back to the a6xx workaround
        #   of UBO-based texconsts. This is done by simply not setting
        #   has_vpc_attr_buf_dyn_texconst.
        # - Sysmem per-primitive VPC varyings. We have to fall back to the a6xx
        #   path for these. Note that this is a much smaller limit than
        #   a6xx/GMEM where the limit is 0x2000. The blob seems to hit a similar
        #   limit, as it also switches to the "a6xx path" at 0x800 varyings, but
        #   there also seems to be a smaller limit, causing corruption with
        #   dEQP-VK.pipeline.monolithic.multisample.storage_16bit.*.1_samples_*
        #   tests for unknown reasons.
        supports_sysmem_varying_storage = False,

        # Blob uses 0x1c0 but that sometimes causes
        # dEQP-VK.transform_feedback.primitives_generated_query.get.*_32bit
        # to fail.
        fs_must_have_non_zero_output_components = True,

        # a740 can only access storage images/texel buffers through 64b
        # descriptors (the 32b descriptors load 0's)
        supports_64b_ssbo_atomics = True,

        # HW bug workaround: fs_must_have_non_zero_output_components
        # breaks vkCreateGraphicsPipelines() when frag shader
        # discards all pixels. OneUI SM8550 (a740v3) is affected.
        # See MR !39988 (Rob Clark / WN).
        #
        # Explicit here because v740_quirks inherits
        # A6XX_PROPS, which predates this field on older
        # Mesa bases.
        ignore_all_frag_outputs_if_discards = True,

        # a740 v3's UBWC fast-clear HW is broken (same class of issue as v750).
        # OneUI ROM is conservative and bypasses GMEM via sysmem in practice;
        # driver-level disable is the only reliable way to avoid UBWC corruption.
        broken_ubwc_fast_clear = True,
    )"#;
    let a740_new = r#"a740_quirks = A6xxProps(
        has_event_write_sample_count = False,
        supports_double_threadsize = False,
        # This is a HW workaround for a bug in HW. The bug was fixed in a750, but
        # it looks like the workaround is also needed there.
        storage_8bit = False,

        # TODO: These are a workaround for a hang on A740. It is unclear what the
        # corrent max is but 262144 is low enough to avoid hangs and high enough
        # to not have a significant impact on perf.
        gmem_vpc_attr_max = 262144,
        sysmem_vpc_attr_max = 262144,
        gmem_vpc_color_max = 262144,
        sysmem_vpc_color_max = 262144,
        gmem_vpc_depth_max = 262144,
        sysmem_vpc_depth_max = 262144,

        # A740 has a bug where it only copies the first value of a VPC-variant
        # register. This means that all VPC-varaint registers will not work
        # correctly. This covers:
        # - UBWC texture mipmap levels (lowering is now unconditionally enabled
        #   on a7xx for simplicity, so no prop for this)
        # - The workaround for reading an array texture with a non-constant
        #   index. Theoretically if the array stride is the same across miplevels
        #   the bug won't show up, but I haven't been able to reproduce this with
        #   our current lowering, so we have to fall back to the a6xx workaround
        #   of UBO-based texconsts. This is done by simply not setting
        #   has_vpc_attr_buf_dyn_texconst.
        # - Sysmem per-primitive VPC varyings. We have to fall back to the a6xx
        #   path for these. Note that this is a much smaller limit than
        #   a6xx/GMEM where the limit is 0x2000. The blob seems to hit a similar
        #   limit, as it also switches to the "a6xx path" at 0x800 varyings, but
        #   there also seems to be a smaller limit, causing corruption with
        #   dEQP-VK.pipeline.monolithic.multisample.storage_16bit.*.1_samples_*
        #   tests for unknown reasons.
        supports_sysmem_varying_storage = False,

        # Blob uses 0x1c0 but that sometimes causes
        # dEQP-VK.transform_feedback.primitives_generated_query.get.*_32bit
        # to fail.
        fs_must_have_non_zero_output_components = True,

        # a740 can only access storage images/texel buffers through 64b
        # descriptors (the 32b descriptors load 0's)
        supports_64b_ssbo_atomics = True,

        # HW bug workaround: fs_must_have_non_zero_output_components
        # breaks vkCreateGraphicsPipelines() when frag shader
        # discards all pixels. OneUI SM8550 (a740v3) is affected.
        # See MR !39988 (Rob Clark / WN).
        #
        # Explicit here because v740_quirks inherits
        # A6XX_PROPS, which predates this field on older
        # Mesa bases.
        ignore_all_frag_outputs_if_discards = True,

        # a740 v3's UBWC fast-clear HW is broken (same class of issue as v750).
        # OneUI ROM is conservative and bypasses GMEM via sysmem in practice;
        # driver-level disable is the only reliable way to avoid UBWC corruption.
        broken_ubwc_fast_clear = True,

        # Gen1 (A7xx): Samsung OneUI 8 (SM8550) fails
        # dEQP-VK.image.image_size.readonly_writeonly_*
        # with the default a6xx_quirks value of True.
        # The v750 / SM8650 (A7xx Gen2) keeps this True
        # in its own quirks and is not affected.
        vs_must_have_non_zero_output_components = False,
    )"#;

    let mut changed = false;
    if content.contains(a730_new) { println!("  a730 quirk already applied"); }
    else if content.contains(a730_old) { content = content.replacen(a730_old, a730_new, 1); changed = true; println!("  a730: supports_yuv_8_8_linear_filtering = True applied"); }
    else { eprintln!("  WARNING: a730 anchor missing - upstream refactored? skipping"); }

    if content.contains(a740_new) { println!("  a740 quirk already applied"); }
    else if content.contains(a740_old) { content = content.replacen(a740_old, a740_new, 1); changed = true; println!("  a740: vs_must_have_non_zero_output_components = False applied"); }
    else { eprintln!("  WARNING: a740 anchor missing - upstream refactored? skipping"); }

    if changed { write(path, &content); }
    println!("apply_a7xx_gen1_quirks: done");
}

/// Run one patcher command. `args` follows the CLI shape: program name first,
/// then the command and its optional arguments. Returns false on bad usage;
/// fatal patch errors still exit the process, as in the standalone binary.
pub fn run(args: &[String]) -> bool {
    if args.len() < 2 {
        eprintln!("usage: clarust-patcher <command> [args...]");
        return false;
    }
    let cmd = args[1].clone();
    let rest: Vec<String> = args.iter().skip(2).cloned().collect();
    match cmd.as_str() {
        "mesa_edit" => cmd_mesa_edit(&rest),
        "a8xx_gpu_ids" => cmd_a8xx_gpu_ids(),
        "a8xx_lrz_color_mask" => cmd_a8xx_lrz_color_mask(),
        "a8xx_resolve_cr_cntl" => cmd_a8xx_resolve_cr_cntl(),
        "apply_a8xx_cat4_rpt" => cmd_apply_a8xx_cat4_rpt(),
        "restore_gen8_profiles" => cmd_restore_gen8_profiles(),
        "apply_a8xx_gpus" => cmd_apply_a8xx_gpus(),
        "apply_a7xx_gen1_quirks" => cmd_apply_a7xx_gen1_quirks(),
        "validate_freedreno_devices" => cmd_validate_freedreno_devices(),
        "fix_gralloc_flushall" => cmd_fix_gralloc_flushall(),
        "add_ubwc_swapchain_usage" => cmd_add_ubwc_swapchain_usage(),
        "add_aimapper_gralloc" => cmd_add_aimapper_gralloc(),
        other => { eprintln!("unknown command: {other}"); return false; }
    }
    true
}

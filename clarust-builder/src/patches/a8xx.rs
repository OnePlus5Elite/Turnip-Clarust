use std::fs;
use std::path::Path;
use crate::patches::util::{self, PatchError};

pub fn apply<F>(repo: &Path, patched: bool, apply_patch: &F) -> Result<(), PatchError>
where
    F: Fn(&str) -> Result<(), PatchError>,
{
    let _ = repo;
    apply_patch("a8xx/0001-device-compatibility.patch")?;

    apply_a8xx_gpus()?;
    apply_a8xx_a825()?;
    apply_a8xx_gpu_ids()?;

    if patched {
        // mesh-and-compute patches in lexical order
        let dir = repo.join("patches/a8xx/mesh-and-compute");
        if dir.is_dir() {
            let mut files: Vec<_> = fs::read_dir(&dir)?
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("patch"))
                .collect();
            files.sort();
            for p in files {
                let name = p.file_name().unwrap().to_string_lossy().to_string();
                apply_patch(&format!("a8xx/mesh-and-compute/{name}"))?;
            }
        }
        apply_patch("a8xx/0002-scope-pipeline-and-mesh-to-a8xx.patch")?;
    }

    restore_gen8_profiles()?;
    apply_a8xx_cat4_rpt()?;
    apply_a8xx_resolve_cr_cntl()?;
    apply_a8xx_lrz_color_mask()?;

    // verify markers (like the shell script did)
    let dev = util::read_text(Path::new("src/freedreno/common/freedreno_devices.py"))?;
    for needle in [
        "name=\"Adreno (TM) 825\"",
        "0x44041430",
        "0x44051431",
    ] {
        if !dev.contains(needle) {
            return Err(PatchError::Msg(format!("A8xx verification failed: missing {needle} in freedreno_devices.py")));
        }
    }
    Ok(())
}

fn apply_a8xx_gpus() -> Result<(), PatchError> {
    let path = Path::new("src/freedreno/common/freedreno_devices.py");
    let mut content = util::read_text(path)?;
    let mut changed = false;

    // A810: add speedbin chip id
    let a810_locate = "GPUId(chip_id=0xffff44010000";
    let a810_old_gpuid = "        GPUId(chip_id=0xffff44010000, name=\"Adreno (TM) 810\"),\n";
    let a810_new_gpuid = "        GPUId(chip_id=0x44010000, name=\"Adreno (TM) 810\"),\n        GPUId(chip_id=0xffff44010000, name=\"Adreno (TM) 810\"),\n";
    if content.contains(a810_locate) {
        if !content.contains("GPUId(chip_id=0x44010000") {
            if content.contains(a810_old_gpuid) {
                content = content.replacen(a810_old_gpuid, a810_new_gpuid, 1);
                println!("  {}: added speedbin chip_id 0x44010000 to A810 entry", path.display());
                changed = true;
            } else {
                util::warn("A810 GPUId anchor missed");
            }
        }
        // disable_gmem in A810 window
        if let Some(idx) = content.find(a810_locate) {
            let end = (idx + 1200).min(content.len());
            let window = &content[idx..end];
            if window.contains("disable_gmem = True,") {
                println!("  A810 disable_gmem already present");
            } else {
                let old_props = "[a7xx_base, a7xx_gen3, a8xx_base, a8xx_gen1, a8xx_vpc_cache_sm, GPUProps(\n            # This is possibly also needed for a830 (and all of a8xx),\n            # move to a8xx_base if confirmed needed for a830.\n            has_fs_tex_prefetch = False,\n        )]";
                let new_props = "[a7xx_base, a7xx_gen3, a8xx_base, a8xx_gen1, a8xx_vpc_cache_sm, GPUProps(\n            # This is possibly also needed for a830 (and all of a8xx),\n            # move to a8xx_base if confirmed needed for a830.\n            has_fs_tex_prefetch = False,\n            disable_gmem = True,\n        )]";
                if content.contains(old_props) {
                    content = content.replacen(old_props, new_props, 1);
                    println!("  {}: injected disable_gmem=True into A810 GPUProps", path.display());
                    changed = true;
                } else {
                    util::warn("A810 inline GPUProps anchor missed");
                }
            }
        }
    } else {
        util::warn("upstream A810 entry not found; skipping A810 modifications");
    }

    // A829
    let a829_locate = "GPUId(chip_id=0x44030a20";
    let a829_old_gpuid = "        GPUId(chip_id=0x44030a20, name=\"Adreno (TM) 829\"), # KGSL\n";
    let a829_new_gpuid = "        GPUId(chip_id=0x44030A00, name=\"Adreno (TM) 829\"), # KGSL\n        GPUId(chip_id=0xffff44030A00, name=\"Adreno (TM) 829\"), # KGSL fallback\n        GPUId(chip_id=0x44030a20, name=\"Adreno (TM) 829\"), # KGSL\n";
    if content.contains(a829_locate) {
        if !content.contains("GPUId(chip_id=0x44030A00") {
            if content.contains(a829_old_gpuid) {
                content = content.replacen(a829_old_gpuid, a829_new_gpuid, 1);
                println!("  {}: added KGSL chip_ids 0x44030A00 / 0xffff44030A00 to A829 entry", path.display());
                changed = true;
            } else {
                util::warn("A829 GPUId anchor missed");
            }
        }
        if let Some(idx) = content.find(a829_locate) {
            let end = (idx + 1200).min(content.len());
            let window = &content[idx..end];
            if window.contains("disable_gmem = True,") {
                println!("  A829 disable_gmem already present");
            } else {
                let old_props = "[a7xx_base, a7xx_gen3, a8xx_base, a8xx_gen2, a8xx_vpc_cache_med,\n         GPUProps(\n            shading_rate_matches_vk = True,  # TODO confirm this\n         )]";
                let new_props = "[a7xx_base, a7xx_gen3, a8xx_base, a8xx_gen2, a8xx_vpc_cache_med,\n         GPUProps(\n            shading_rate_matches_vk = True,  # TODO confirm this\n            disable_gmem = True,\n         )]";
                if content.contains(old_props) {
                    content = content.replacen(old_props, new_props, 1);
                    println!("  {}: injected disable_gmem=True into A829 GPUProps", path.display());
                    changed = true;
                } else {
                    util::warn("A829 inline GPUProps anchor missed");
                }
            }
        }
    } else {
        util::warn("upstream A829 entry not found; skipping A829 modifications");
    }

    if changed {
        util::write_text(path, &content)?;
    }
    Ok(())
}

fn apply_a8xx_a825() -> Result<(), PatchError> {
    let path = Path::new("src/freedreno/common/freedreno_devices.py");
    let mut content = util::read_text(path)?;
    let a810_locate = "GPUId(chip_id=0xffff44010000";
    let a825_block = r#"

add_gpus([
        GPUId(chip_id=0x44030000, name=\"Adreno (TM) 825\"), # KGSL
        GPUId(chip_id=0xffff44030000, name=\"Adreno (TM) 825\"),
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
    // If A825 already present by name, skip insertion logic (aliases handled by gpu_ids).
    if content.contains("name=\"FD825\"") || content.contains("name=\"Adreno (TM) 825\"") {
        println!("  A825 entry already present, skipping");
        return Ok(());
    }
    let Some(a810_idx) = content.find(a810_locate) else {
        util::warn("cannot locate A810 anchor for A825 insertion");
        return Ok(());
    };
    let end_anchor = "        raw_magic_regs = a8xx_base_raw_magic_regs,\n    ))\n";
    let Some(rel) = content[a810_idx..].find(end_anchor) else {
        util::warn("cannot locate A810 close-paren for A825 insertion");
        return Ok(());
    };
    let insert_at = a810_idx + rel + end_anchor.len();
    content.insert_str(insert_at, a825_block);
    util::write_text(path, &content)?;
    println!("  {}: inserted A825 entry after A810", path.display());
    Ok(())
}

fn apply_a8xx_gpu_ids() -> Result<(), PatchError> {
    let path = Path::new("src/freedreno/common/freedreno_devices.py");
    let mut text = util::read_text(path)?;
    let mut changed = false;

    let put_ids = |anchor_ids: &[&str], wanted: &[(&str,&str)], description: &str, text: &mut String, changed: &mut bool| -> Result<(), PatchError> {
        let mut found_idx: Option<usize> = None;
        for cand in anchor_ids {
            let needle = format!("GPUId(chip_id={}", cand);
            if let Some(pos) = text.find(&needle) {
                found_idx = Some(pos);
                break;
            }
            // case-insensitive-ish: also try lowercase
            let needle2 = format!("GPUId(chip_id={}", cand.to_lowercase());
            if let Some(pos) = text.to_lowercase().find(&needle2.to_lowercase()) {
                // map back by searching original
                if let Some(p2) = text.find(&needle2) { found_idx = Some(p2); break; }
                // fallback: just use pos
                found_idx = Some(pos);
                break;
            }
        }
        let found = found_idx.ok_or_else(|| PatchError::Msg(format!("{}: cannot locate {} group; upstream layout changed", path.display(), description)))?;
        let _start = text[..found].rfind("add_gpus([").ok_or_else(|| PatchError::Msg(format!("{}: cannot locate boundaries of {} group", path.display(), description)))?;
        let stop_rel = text[found..].find("], A6xxGPUInfo(").ok_or_else(|| PatchError::Msg(format!("{}: cannot locate boundaries of {} group", path.display(), description)))?;
        let stop = found + stop_rel;
        let mut additions = String::new();
        for (chip_id, name) in wanted {
            let needle = format!("GPUId(chip_id={}", chip_id);
            let needle_l = needle.to_lowercase();
            if text.to_lowercase().contains(&needle_l) {
                println!("  {}: {} already present", path.display(), chip_id);
            } else {
                additions.push_str(&format!("        GPUId(chip_id={}, name=\"Adreno (TM) {}\"), # KGSL\n", chip_id, name));
            }
        }
        if !additions.is_empty() {
            text.insert_str(stop, &additions);
            println!("  {}: added {} IDs {}", path.display(), description, wanted.iter().map(|(c,_)|*c).collect::<Vec<_>>().join(", "));
            *changed = true;
        }
        Ok(())
    };

    put_ids(&["0xffff44010000", "0x44010000"], &[("0x44010000","810"), ("0xffff44010200","812"), ("0x44010200","812")], "A810/A812", &mut text, &mut changed)?;
    put_ids(&["0x44030a20", "0x44030a00", "0xffff44030a00"], &[("0x44030A00","829"), ("0xffff44030A00","829")], "A829", &mut text, &mut changed)?;
    put_ids(&["0xffff44050A31", "0x44050A31"], &[("0x44041430","845"), ("0x44051431","850")], "3-slice A840", &mut text, &mut changed)?;

    if changed { util::write_text(path, &text)?; }
    Ok(())
}

fn restore_gen8_profiles() -> Result<(), PatchError> {
    // Mirrors patches/a8xx/restore_gen8_profiles.py
    util::replace_literal(
        "src/freedreno/ir3/ir3_compiler.c",
        "const char *ir3_shader_override_path = NULL;\n\n",
        "const char *ir3_shader_override_path = NULL;\n\nstruct ir3_gpu_profile\nir3_get_gpu_profile(uint32_t chip_id)\n{\n    switch (chip_id) {\n    case 0x44010000: /* Adreno 810 */\n        return (struct ir3_gpu_profile){90, 4, 4, false};\n    case 0x44030000: /* Adreno 825 */\n        return (struct ir3_gpu_profile){85, 8, 8, true};\n    case 0x44030A20: /* Adreno 829 */\n        return (struct ir3_gpu_profile){80, 10, 8, true};\n    case 0x44050001: /* Adreno 830 */\n        return (struct ir3_gpu_profile){75, 16, 12, true};\n    case 0x43050A31: /* Adreno 830 variant */\n        return (struct ir3_gpu_profile){75, 16, 12, true};\n    case 0x43050A32: /* Adreno 840 */\n        return (struct ir3_gpu_profile){70, 20, 16, true};\n    default:\n        return (struct ir3_gpu_profile){85, 8, 8, false};\n    }\n}\n\nuint32_t\nir3_effective_reg_size(struct ir3_compiler *compiler)\n{\n    struct ir3_gpu_profile profile = ir3_get_gpu_profile(compiler->dev_id->chip_id);\n    return compiler->reg_size_vec4 * profile.reg_efficiency / 100;\n}\n\n",
        "Gen8 IR3 profile table",
    )?;

    util::replace_literal(
        "src/freedreno/ir3/ir3_compiler.h",
        "struct ir3_compiler {\n",
        "struct ir3_gpu_profile {\n    uint32_t reg_efficiency;\n    uint32_t max_sy_inflight;\n    uint32_t max_ss_inflight;\n    bool force_double_threadsize;\n};\n\nstruct ir3_compiler {\n",
        "Gen8 IR3 profile structure",
    )?;

    util::replace_literal(
        "src/freedreno/ir3/ir3_compiler.h",
        "\nENDC;\n",
        "\n/* ========== A8XX HELPER FUNCTIONS ========== */\n\nstruct ir3_gpu_profile;\nstruct ir3_gpu_profile ir3_get_gpu_profile(uint32_t chip_id);\nuint32_t ir3_effective_reg_size(struct ir3_compiler *compiler);\n\nstatic inline bool\nir3_force_double_threadsize(struct ir3_compiler *compiler)\n{\n   if (compiler->gen >= 8) {\n      struct ir3_gpu_profile profile = ir3_get_gpu_profile(compiler->dev_id->chip_id);\n      return profile.force_double_threadsize;\n   }\n   return compiler->info->props.supports_double_threadsize;\n}\n\n/* Helper function to check if A8XX should use aggressive const limits */\nstatic inline bool\nir3_use_aggressive_const_limits(struct ir3_compiler *compiler)\n{\n   return compiler->gen >= 8;\n}\n\n/* Helper function to get optimal delay slots for current gen */\nstatic inline unsigned\nir3_get_alu_to_alu_delay(struct ir3_compiler *compiler)\n{\n   if (compiler->gen >= 8)\n      return 1;\n   if (compiler->gen >= 7)\n      return 2;\n   return 3;\n}\n\nstatic inline unsigned\nir3_get_non_alu_delay(struct ir3_compiler *compiler)\n{\n   if (compiler->gen >= 8)\n      return 4;\n   if (compiler->gen >= 7)\n      return 5;\n   return 6;\n}\n\n/* ========== END A8XX HELPER FUNCTIONS ========== */\n\nENDC;\n",
        "Gen8 IR3 profile helpers",
    )?;

    util::replace_literal(
        "src/freedreno/vulkan/tu_cmd_buffer.cc",
        "   if (tu7_cb_disable_reason(disable_cb, cmd, \"disable_cb\") ||\n",
        "   if (tu7_cb_disable_reason(\n          cmd->device->physical_device->info->chip == A8XX &&\n          !TU_DEBUG(FORCE_CONCURRENT_BINNING), cmd, \"A8xx concurrent binning disabled\") ||\n       tu7_cb_disable_reason(disable_cb, cmd, \"disable_cb\") ||\n",
        "A8xx concurrent binning default",
    )?;

    util::replace_literal(
        "src/freedreno/vulkan/tu_cmd_buffer.cc",
        "       cmd_buffer->device->instance->drirc.perf.allow_concurrent_binning) {\n",
        "       (CHIP < A8XX || TU_DEBUG(FORCE_CONCURRENT_BINNING)) &&\n       cmd_buffer->device->instance->drirc.perf.allow_concurrent_binning) {\n",
        "A8xx concurrent binning barrier guard",
    )?;
    Ok(())
}

fn apply_a8xx_cat4_rpt() -> Result<(), PatchError> {
    util::replace_literal(
        "src/freedreno/ir3/ir3.c",
        "   case 4:\n      return opc != OPC_RCP;\n",
        "   case 4:\n      if (compiler->dev_id->chip_id == UINT64_C(0x44041430) ||\n          compiler->dev_id->chip_id == UINT64_C(0x44051431))\n         return false;\n      return opc != OPC_RCP;\n",
        "no category-4 repeat on A845 / A850",
    )
}

fn apply_a8xx_resolve_cr_cntl() -> Result<(), PatchError> {
    util::replace_literal(
        "src/freedreno/common/freedreno_devices.py",
        "        [A6XXRegs.REG_A8XX_RB_RESOLVE_CNTL_5, 0x00000001],\n",
        "        [A6XXRegs.REG_A8XX_RB_RESOLVE_CR_CNTL, 0x00000001],\n        [A6XXRegs.REG_A8XX_RB_RESOLVE_CNTL_5, 0x00000001],\n",
        "A8XX RB_RESOLVE_CR_CNTL in the preamble",
    )
}

fn apply_a8xx_lrz_color_mask() -> Result<(), PatchError> {
    let pipeline = "src/freedreno/vulkan/tu_pipeline.cc";
    util::replace_literal(
        pipeline,
        "      MAX2(cb->attachment_count, 1) : cb->attachment_count;\n   return 8 + 5 * num_rts;\n",
        "      MAX2(cb->attachment_count, 1) : cb->attachment_count;\n   return 8 + (CHIP >= A8XX ? 2 : 0) + 5 * num_rts;\n",
        "blend state size with GRAS_LRZ_COLOR_COMP_MASK",
    )?;
    util::replace_literal(
        pipeline,
        "   unsigned num_remapped_rts = 0;\n   for (unsigned i = 0; i < num_rts; i++) {\n",
        "   unsigned num_remapped_rts = 0;\n   uint32_t lrz_color_comp_mask = 0;\n   for (unsigned i = 0; i < num_rts; i++) {\n",
        "LRZ color component mask accumulator",
    )?;
    util::replace_literal(
        pipeline,
        "      if ((cb->color_write_enables & (1u << i)) && i < cb->attachment_count) {\n         const enum a3xx_rb_blend_opcode color_op",
        "      if ((cb->color_write_enables & (1u << i)) && i < cb->attachment_count) {\n         if (CHIP >= A8XX && remapped_idx < 8)\n            lrz_color_comp_mask |= (att->write_mask & 0xf) << (remapped_idx * 4);\n         const enum a3xx_rb_blend_opcode color_op",
        "per-MRT write masks into the LRZ color component mask",
    )?;
    util::replace_literal(
        pipeline,
        "   tu_cs_emit_regs(cs, A6XX_RB_PS_MRT_CNTL(.mrt = num_remapped_rts));\n}\n",
        "   tu_cs_emit_regs(cs, A6XX_RB_PS_MRT_CNTL(.mrt = num_remapped_rts));\n   if (CHIP >= A8XX)\n      tu_cs_emit_regs(cs, GRAS_LRZ_COLOR_COMP_MASK(CHIP, .dword = lrz_color_comp_mask));\n}\n",
        "A8XX GRAS_LRZ_COLOR_COMP_MASK in the blend state",
    )?;
    Ok(())
}

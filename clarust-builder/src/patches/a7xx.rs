use std::path::Path;
use crate::patches::util::{self, PatchError};

pub fn apply_gen1_quirks() -> Result<(), PatchError> {
    let path = Path::new("src/freedreno/common/freedreno_devices.py");
    if !path.exists() {
        util::warn("freedreno_devices.py missing; skipping a7xx gen1 quirks");
        return Ok(());
    }
    let mut content = util::read_text(path)?;
    let anchor = "a7xx_gen1 = GPUProps(";
    let Some(start) = content.find(anchor) else {
        util::warn("a7xx_gen1 anchor not matched, skipping");
        return Ok(());
    };
    // find the closing ')' of this block at start of line (approx): next line that is just ")" or ")\n"
    let rest = &content[start..];
    // limit scan window
    let window_end = rest.find("\na7xx_").unwrap_or_else(|| rest.len().min(4000));
    let block = &rest[..window_end];
    let mut new_block = block.to_string();
    for key in ["has_early_preamble", "has_scalar_predicates"] {
        let needle = format!("{key} = True");
        if new_block.contains(&needle) {
            new_block = new_block.replacen(&needle, &format!("{key} = False"), 1);
        } else if new_block.contains(&format!("{key} = False")) {
            // already false
        } else {
            // insert before closing paren of the block (last ')')
            if let Some(pos) = new_block.rfind(')') {
                new_block.insert_str(pos, &format!("        {key} = False,\n"));
            }
        }
    }
    if new_block == block {
        println!("  {}: a7xx_gen1 quirks already applied", path.display());
        return Ok(());
    }
    content.replace_range(start..start + window_end, &new_block);
    // basic syntax sanity: ensure it still contains the anchor
    if !content.contains(anchor) {
        return Err(PatchError::Msg("a7xx_gen1 quirks patch corrupted file".into()));
    }
    util::write_text(path, &content)?;
    println!("  {}: set has_early_preamble=False, has_scalar_predicates=False in a7xx_gen1", path.display());
    Ok(())
}

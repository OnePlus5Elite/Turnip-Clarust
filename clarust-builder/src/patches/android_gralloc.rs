use std::path::Path;
use crate::patches::util::{self, PatchError};

pub fn apply() -> Result<(), PatchError> {
    let gralloc = Path::new("src/util/u_gralloc/u_gralloc_fallback.c");
    if !gralloc.exists() {
        return Err(PatchError::Msg(format!("{}: missing", gralloc.display())));
    }
    let content = util::read_text(gralloc)?;

    let old_block = r#"   uint32_t gmsm = ('g' << 24) | ('m' << 16) | ('s' << 8) | 'm';
   if (hnd->handle->numInts >= 2 && hnd->handle->data[hnd->handle->numFds] == gmsm) {
      /* This UBWC flag was introduced in a5xx. */
      bool ubwc = hnd->handle->data[hnd->handle->numFds + 1] & 0x08000000;
      out->modifier = ubwc ? DRM_FORMAT_MOD_QCOM_COMPRESSED : DRM_FORMAT_MOD_LINEAR;
   }"#;

    let new_block = r#"   /* UBWC flag detection - bypass legacy gmsm magic check for A8XX/A840.
    * Newer Qualcomm gralloc no longer writes the 'gmsm' header.
    * Without this fix, UBWC buffers are treated as linear -> horizontal lines.
    */
   /* This UBWC flag was introduced in a5xx. */
   if (hnd->handle->numInts >= 2) {
      bool ubwc = hnd->handle->data[hnd->handle->numFds + 1] & 0x08000000;
      out->modifier = ubwc ? DRM_FORMAT_MOD_QCOM_COMPRESSED : DRM_FORMAT_MOD_LINEAR;
   }"#;

    if content.contains(new_block) {
        println!("  {}: bounds-checked UBWC detection already applied", gralloc.display());
        return Ok(());
    }
    if content.contains(old_block) {
        let replaced = content.replacen(old_block, new_block, 1);
        util::write_text(gralloc, &replaced)?;
        println!("  {}: replaced legacy gmsm guard", gralloc.display());
        return Ok(());
    }
    // upstream may have changed; do not hard-fail the whole build, but warn loudly
    util::warn(&format!("{}: unknown UBWC detection layout (upstream changed?) - skipping", gralloc.display()));
    Ok(())
}

use std::path::Path;
use crate::patches::util::{self, PatchError};

fn replace_all_in_file(path: &Path, from: &str, to: &str) -> Result<bool, PatchError> {
    if !path.exists() { return Ok(false); }
    let text = util::read_text(path)?;
    if !text.contains(from) { return Ok(false); }
    let new = text.replace(from, to);
    if new != text {
        util::write_text(path, &new)?;
        return Ok(true);
    }
    Ok(false)
}

fn regex_like_replace_native_handle(s: &str) -> String {
    // Equivalent of: s/([a-zA-Z0-9_]+)->handle->/((const native_handle_t *)\1->handle)->/g
    let mut out = String::with_capacity(s.len() + 64);
    let mut i = 0usize;
    let b = s.as_bytes();
    while i < b.len() {
        if i + 10 <= b.len() && &b[i..i + 10] == b"->handle->" {
            let mut j = i;
            while j > 0 {
                let c = b[j - 1] as char;
                if c.is_ascii_alphanumeric() || c == '_' { j -= 1; } else { break; }
            }
            if j < i {
                let ident_len = i - j;
                let cur_len = out.len();
                if cur_len >= ident_len && &out[cur_len - ident_len..] == &s[j..i] {
                    out.truncate(cur_len - ident_len);
                    out.push_str("((const native_handle_t *)");
                    out.push_str(&s[j..i]);
                    out.push_str("->handle)->");
                    i += 10;
                    continue;
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub fn apply_android_ndk_fixes(mesa_dir: &Path) -> Result<(), PatchError> {
    let _ = replace_all_in_file(
        &mesa_dir.join("include/android_stub/cutils/native_handle.h"),
        "typedef const native_handle_t* buffer_handle_t;",
        "typedef void* buffer_handle_t;",
    );

    let fallback = mesa_dir.join("src/util/u_gralloc/u_gralloc_fallback.c");
    if fallback.exists() {
        let t = util::read_text(&fallback)?;
        let n = t.replace(", hnd->handle", ", (void *)hnd->handle");
        if n != t { util::write_text(&fallback, &n)?; }
    }

    let vk_android = mesa_dir.join("src/vulkan/runtime/vk_android.c");
    if vk_android.exists() {
        let t = util::read_text(&vk_android)?;
        let mut n = regex_like_replace_native_handle(&t);
        n = n.replace("anb->handle->", "((const native_handle_t *)anb->handle)->");
        if n != t { util::write_text(&vk_android, &n)?; }
    }

    let meson_build = mesa_dir.join("meson.build");
    if meson_build.exists() {
        let t = util::read_text(&meson_build)?;
        let filtered: Vec<&str> = t
            .lines()
            .filter(|l| !l.contains("-Werror=gnu-empty-initializer"))
            .collect();
        let mut n = filtered.join("\n");
        if t.ends_with('\n') { n.push('\n'); }
        if n != t { util::write_text(&meson_build, &n)?; }
    }
    Ok(())
}

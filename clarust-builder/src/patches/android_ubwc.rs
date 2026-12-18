use std::path::Path;
use crate::patches::util::{self, PatchError};

pub fn apply() -> Result<(), PatchError> {
    let vk_android = Path::new("src/vulkan/runtime/vk_android.c");
    let vk_phys_dev_h = Path::new("src/vulkan/runtime/vk_physical_device.h");
    let tu_device = Path::new("src/freedreno/vulkan/tu_device.cc");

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

    if vk_phys_dev_h.exists() {
        let pdev_h = util::read_text(vk_phys_dev_h)?;
        if pdev_h.contains(field_name) && !pdev_h.contains(our_marker) {
            println!("  upstream now provides its own vendor AHB usage field - anchor absent / upstream absorbed, skipping");
            println!("add_ubwc_swapchain_usage: done");
            return Ok(());
        }
    }

    // Required anchors: fail if missing (this patch is critical).
    util::edit_soft_required(vk_android, anchor_ahb, new_ahb, "vendor UBWC bit on the AHB usage answer")?;
    util::edit_soft_required(vk_phys_dev_h, anchor_pdev, new_pdev, "vk_physical_device vendor-usage field")?;
    util::edit_soft_required(tu_device, anchor_tu, new_tu, "turnip sets the vendor usage bit")?;

    println!("add_ubwc_swapchain_usage: done");
    Ok(())
}

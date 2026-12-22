/* The part of NVIDIA's NGX SDK the engine uses: DLSS super resolution and DLAA on Vulkan. Frame generation, ray
 * reconstruction and the online model update (NVSDK_NGX_UpdateFeature) are left out on purpose. */
#include <vulkan/vulkan.h>
#include <string.h>
#include "nvsdk_ngx_vk.h"
#include "nvsdk_ngx_helpers.h"
#include "nvsdk_ngx_helpers_vk.h"

#define PROJECT_ID "6d1f3c5e-94a7-4f0b-8b1e-2c7a5d90e3f4"
#define ENGINE_VERSION "1.0"

typedef struct {
    const wchar_t *data_dir; /* where NGX may write */
    const wchar_t *dll_dir;  /* where nvngx_dlss.dll is */
} Mc3Paths;

typedef struct {
    VkImageView view;
    VkImage image;
    uint32_t format, width, height, write;
} Mc3Image;

static NVSDK_NGX_Parameter *params = NULL;

static void common_info(const Mc3Paths *p, NVSDK_NGX_FeatureCommonInfo *info) {
    memset(info, 0, sizeof *info);
    info->PathListInfo.Path = (wchar_t const *const *)&p->dll_dir;
    info->PathListInfo.Length = 1;
    info->LoggingInfo.MinimumLoggingLevel = NVSDK_NGX_LOGGING_LEVEL_OFF;
}

static void discovery(const Mc3Paths *p, const NVSDK_NGX_FeatureCommonInfo *common, NVSDK_NGX_FeatureDiscoveryInfo *d) {
    memset(d, 0, sizeof *d);
    d->SDKVersion = NVSDK_NGX_Version_API;
    d->FeatureID = NVSDK_NGX_Feature_SuperSampling;
    d->Identifier.IdentifierType = NVSDK_NGX_Application_Identifier_Type_Project_Id;
    d->Identifier.v.ProjectDesc.ProjectId = PROJECT_ID;
    d->Identifier.v.ProjectDesc.EngineType = NVSDK_NGX_ENGINE_TYPE_CUSTOM;
    d->Identifier.v.ProjectDesc.EngineVersion = ENGINE_VERSION;
    d->ApplicationDataPath = p->data_dir;
    d->FeatureInfo = common;
}

/* The Vulkan extensions DLSS needs: of the instance, or with `device` of the device. */
uint32_t mc3_ngx_extensions(const Mc3Paths *p, VkInstance instance, VkPhysicalDevice device, uint32_t *count, VkExtensionProperties **list) {
    NVSDK_NGX_FeatureCommonInfo common;
    NVSDK_NGX_FeatureDiscoveryInfo d;
    common_info(p, &common);
    discovery(p, &common, &d);
    *count = 0;
    *list = NULL;
    return device ? NVSDK_NGX_VULKAN_GetFeatureDeviceExtensionRequirements(instance, device, &d, count, list)
                  : NVSDK_NGX_VULKAN_GetFeatureInstanceExtensionRequirements(&d, count, list);
}

uint32_t mc3_ngx_init(const Mc3Paths *p, VkInstance instance, VkPhysicalDevice physical, VkDevice device, PFN_vkGetInstanceProcAddr gipa, PFN_vkGetDeviceProcAddr gdpa) {
    NVSDK_NGX_FeatureCommonInfo common;
    int available = 0;
    NVSDK_NGX_Result r;
    common_info(p, &common);
    r = NVSDK_NGX_VULKAN_Init_with_ProjectID(PROJECT_ID, NVSDK_NGX_ENGINE_TYPE_CUSTOM, ENGINE_VERSION, p->data_dir, instance, physical, device, gipa, gdpa, &common, NVSDK_NGX_Version_API);
    if (NVSDK_NGX_FAILED(r)) return r;
    r = NVSDK_NGX_VULKAN_GetCapabilityParameters(&params);
    if (NVSDK_NGX_FAILED(r)) { NVSDK_NGX_VULKAN_Shutdown1(device); return r; }
    r = NVSDK_NGX_Parameter_GetI(params, NVSDK_NGX_Parameter_SuperSampling_Available, &available);
    if (NVSDK_NGX_FAILED(r) || !available) {
        NVSDK_NGX_VULKAN_DestroyParameters(params);
        params = NULL;
        NVSDK_NGX_VULKAN_Shutdown1(device);
        return NVSDK_NGX_FAILED(r) ? r : NVSDK_NGX_Result_FAIL_FeatureNotSupported;
    }
    return NVSDK_NGX_Result_Success;
}

void mc3_ngx_shutdown(VkDevice device) {
    if (params) NVSDK_NGX_VULKAN_DestroyParameters(params);
    params = NULL;
    NVSDK_NGX_VULKAN_Shutdown1(device);
}

/* The size a mode renders at for an output size. */
uint32_t mc3_ngx_optimal(uint32_t w, uint32_t h, int mode, uint32_t *rw, uint32_t *rh) {
    unsigned maxw, maxh, minw, minh;
    float sharpness;
    return NGX_DLSS_GET_OPTIMAL_SETTINGS(params, w, h, (NVSDK_NGX_PerfQuality_Value)mode, rw, rh, &maxw, &maxh, &minw, &minh, &sharpness);
}

uint32_t mc3_ngx_create(VkCommandBuffer cmd, uint32_t rw, uint32_t rh, uint32_t w, uint32_t h, int mode, uint32_t preset, NVSDK_NGX_Handle **handle) {
    static const char *const hints[] = {
        NVSDK_NGX_Parameter_DLSS_Hint_Render_Preset_DLAA, NVSDK_NGX_Parameter_DLSS_Hint_Render_Preset_Quality,
        NVSDK_NGX_Parameter_DLSS_Hint_Render_Preset_Balanced, NVSDK_NGX_Parameter_DLSS_Hint_Render_Preset_Performance,
        NVSDK_NGX_Parameter_DLSS_Hint_Render_Preset_UltraPerformance,
    };
    NVSDK_NGX_DLSS_Create_Params c;
    int i;
    for (i = 0; i < 5; i++) NVSDK_NGX_Parameter_SetUI(params, hints[i], preset);
    NVSDK_NGX_Parameter_SetI(params, NVSDK_NGX_Parameter_FreeMemOnReleaseFeature, 1);
    memset(&c, 0, sizeof c);
    c.Feature.InWidth = rw;
    c.Feature.InHeight = rh;
    c.Feature.InTargetWidth = w;
    c.Feature.InTargetHeight = h;
    c.Feature.InPerfQualityValue = (NVSDK_NGX_PerfQuality_Value)mode;
    /* Gamma-encoded 0..1 colour (no IsHDR), motion at the render size without jitter, depth 0 near .. 1 far. */
    c.InFeatureCreateFlags = NVSDK_NGX_DLSS_Feature_Flags_MVLowRes | NVSDK_NGX_DLSS_Feature_Flags_AutoExposure;
    return NGX_VULKAN_CREATE_DLSS_EXT(cmd, 1, 1, handle, params, &c);
}

static NVSDK_NGX_Resource_VK resource(const Mc3Image *i) {
    VkImageSubresourceRange range = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
    return NVSDK_NGX_Create_ImageView_Resource_VK(i->view, i->image, range, (VkFormat)i->format, i->width, i->height, i->write != 0);
}

/* images: colour, depth, motion, output. */
uint32_t mc3_ngx_evaluate(VkCommandBuffer cmd, NVSDK_NGX_Handle *handle, const Mc3Image images[4], float jx, float jy, int reset, float ms) {
    NVSDK_NGX_Resource_VK r[4];
    NVSDK_NGX_VK_DLSS_Eval_Params e;
    int i;
    for (i = 0; i < 4; i++) r[i] = resource(&images[i]);
    memset(&e, 0, sizeof e);
    e.Feature.pInColor = &r[0];
    e.pInDepth = &r[1];
    e.pInMotionVectors = &r[2];
    e.Feature.pInOutput = &r[3];
    e.InJitterOffsetX = jx;
    e.InJitterOffsetY = jy;
    e.InRenderSubrectDimensions.Width = images[0].width;
    e.InRenderSubrectDimensions.Height = images[0].height;
    e.InReset = reset;
    e.InMVScaleX = 1.0f;
    e.InMVScaleY = 1.0f;
    e.InFrameTimeDeltaInMsec = ms;
    return NGX_VULKAN_EVALUATE_DLSS_EXT(cmd, handle, params, &e);
}

uint32_t mc3_ngx_release(NVSDK_NGX_Handle *handle) {
    return NVSDK_NGX_VULKAN_ReleaseFeature(handle);
}

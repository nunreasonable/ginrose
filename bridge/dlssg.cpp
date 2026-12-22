// SPDX-License-Identifier: MIT
//
// The bridge between Rosemary and NVIDIA DLSS; see
// ginrose_dlssg.h. Built on the player's machine against NVIDIA's NGX SDK.

#include "ginrose_dlssg.h"

#include <dlfcn.h>
#include <algorithm>
#include <atomic>
#include <cstdlib>
#include <cstring>
#include <mutex>
#include <string>
#include <vector>

#include "nvsdk_ngx_helpers_dlssg_vk.h"
#include "nvsdk_ngx_helpers_vk.h"

namespace {

// Ginrose's own NGX project id: NGX asks every program for one.
const char PROJECT_ID[] = "4367b30f-3cb2-450f-a446-72f128fd49c3";
const char ENGINE_VERSION[] = "1.0";

std::wstring widen(const std::string &text) {
    std::wstring wide(text.size() + 1, L'\0');
    size_t length = std::mbstowcs(wide.data(), text.c_str(), wide.size());
    if (length == static_cast<size_t>(-1)) {
        return std::wstring(text.begin(), text.end());
    }
    wide.resize(length);
    return wide;
}

// NVIDIA's feature library sits next to this bridge.
std::wstring &feature_dir() {
    static std::wstring dir = [] {
        Dl_info info{};
        std::string path;
        if (dladdr(reinterpret_cast<void *>(&ginrose_dlssg_abi), &info) && info.dli_fname) {
            path = info.dli_fname;
        }
        size_t slash = path.rfind('/');
        return widen(slash == std::string::npos ? "." : path.substr(0, slash));
    }();
    return dir;
}

std::wstring log_dir = L".";
const wchar_t *feature_paths[1];
NVSDK_NGX_FeatureCommonInfo common{};
// Each feature has parameters of its own: they are used from two threads.
NVSDK_NGX_Parameter *parameters = nullptr, *picture_parameters = nullptr;
uint32_t used = GINROSE_DLSS_FRAMES;
// NGX itself must not be called from two threads at once.
std::mutex ngx;
std::vector<std::string> instance_names, device_names;
std::vector<const char *> instance_list, device_list;

std::atomic<uint64_t> evaluated{0}, failed{0};
std::atomic<uint32_t> last_result{NVSDK_NGX_Result_Success};

const NVSDK_NGX_FeatureCommonInfo *common_info() {
    feature_paths[0] = feature_dir().c_str();
    common.PathListInfo.Path = feature_paths;
    common.PathListInfo.Length = 1;
    common.LoggingInfo.MinimumLoggingLevel = NVSDK_NGX_LOGGING_LEVEL_ON;
    return &common;
}

NVSDK_NGX_FeatureDiscoveryInfo discovery(NVSDK_NGX_Feature feature) {
    NVSDK_NGX_FeatureDiscoveryInfo info{};
    info.SDKVersion = NVSDK_NGX_Version_API;
    info.FeatureID = feature;
    info.Identifier.IdentifierType = NVSDK_NGX_Application_Identifier_Type_Project_Id;
    info.Identifier.v.ProjectDesc.ProjectId = PROJECT_ID;
    info.Identifier.v.ProjectDesc.EngineType = NVSDK_NGX_ENGINE_TYPE_CUSTOM;
    info.Identifier.v.ProjectDesc.EngineVersion = ENGINE_VERSION;
    info.ApplicationDataPath = log_dir.c_str();
    info.FeatureInfo = common_info();
    return info;
}

uint32_t outcome(NVSDK_NGX_Result result) {
    return NVSDK_NGX_FAILED(result) ? static_cast<uint32_t>(result) : 0;
}

std::vector<NVSDK_NGX_Feature> features_used() {
    std::vector<NVSDK_NGX_Feature> features;
    if (used & GINROSE_DLSS_FRAMES) {
        features.push_back(NVSDK_NGX_Feature_FrameGeneration);
    }
    if (used & GINROSE_DLSS_PICTURE) {
        features.push_back(NVSDK_NGX_Feature_SuperSampling);
    }
    return features;
}

// Every name `ask` finds for the features used, each once.
template <typename Ask>
uint32_t collect(Ask ask, std::vector<std::string> &names, std::vector<const char *> &list) {
    names.clear();
    list.clear();
    for (NVSDK_NGX_Feature feature : features_used()) {
        NVSDK_NGX_FeatureDiscoveryInfo info = discovery(feature);
        uint32_t count = 0;
        VkExtensionProperties *found = nullptr;
        NVSDK_NGX_Result result = ask(&info, &count, &found);
        if (NVSDK_NGX_FAILED(result)) {
            return outcome(result);
        }
        for (uint32_t i = 0; i < count; i++) {
            std::string name = found[i].extensionName;
            if (std::find(names.begin(), names.end(), name) == names.end()) {
                names.push_back(name);
            }
        }
    }
    for (const std::string &name : names) {
        list.push_back(name.c_str());
    }
    return 0;
}

// 0 when the device has the feature, or else why it does not.
uint32_t available(NVSDK_NGX_Parameter *from, const char *name, const char *reason) {
    unsigned int has = 0;
    NVSDK_NGX_Parameter_GetUI(from, name, &has);
    if (has) {
        return 0;
    }
    int why = NVSDK_NGX_Result_Fail;
    NVSDK_NGX_Parameter_GetI(from, reason, &why);
    return NVSDK_NGX_FAILED(static_cast<NVSDK_NGX_Result>(why)) ? static_cast<uint32_t>(why)
                                                                : NVSDK_NGX_Result_Fail;
}

bool is_depth(VkFormat format) {
    switch (format) {
    case VK_FORMAT_D16_UNORM:
    case VK_FORMAT_X8_D24_UNORM_PACK32:
    case VK_FORMAT_D32_SFLOAT:
    case VK_FORMAT_D16_UNORM_S8_UINT:
    case VK_FORMAT_D24_UNORM_S8_UINT:
    case VK_FORMAT_D32_SFLOAT_S8_UINT:
        return true;
    default:
        return false;
    }
}

NVSDK_NGX_Resource_VK resource(const ginrose_dlssg_image &image, bool writes) {
    VkImageSubresourceRange range{};
    range.aspectMask = is_depth(image.format) ? VK_IMAGE_ASPECT_DEPTH_BIT : VK_IMAGE_ASPECT_COLOR_BIT;
    range.levelCount = 1;
    range.layerCount = 1;
    return NVSDK_NGX_Create_ImageView_Resource_VK(image.view, image.image, range, image.format,
                                                  image.width, image.height, writes);
}

void copy_matrix(float (&to)[4][4], const float (&from)[16]) {
    for (int r = 0; r < 4; r++) {
        for (int c = 0; c < 4; c++) {
            to[r][c] = from[4 * r + c];
        }
    }
}

NVSDK_NGX_Dimensions size_of(const ginrose_dlssg_image &image) {
    return {image.width, image.height};
}

} // namespace

extern "C" {

uint32_t ginrose_dlssg_abi(void) { return GINROSE_DLSSG_ABI; }

void ginrose_dlssg_use(uint32_t features) { used = features; }

uint32_t ginrose_dlssg_instance_extensions(uint32_t *count, const char *const **names) {
    uint32_t failure = collect(NVSDK_NGX_VULKAN_GetFeatureInstanceExtensionRequirements,
                               instance_names, instance_list);
    *count = static_cast<uint32_t>(instance_list.size());
    *names = instance_list.data();
    return failure;
}

uint32_t ginrose_dlssg_device_extensions(VkInstance instance, VkPhysicalDevice physical,
                                         uint32_t *count, const char *const **names) {
    auto ask = [&](const NVSDK_NGX_FeatureDiscoveryInfo *info, uint32_t *found_count,
                   VkExtensionProperties **found) {
        return NVSDK_NGX_VULKAN_GetFeatureDeviceExtensionRequirements(instance, physical, info,
                                                                      found_count, found);
    };
    uint32_t failure = collect(ask, device_names, device_list);
    *count = static_cast<uint32_t>(device_list.size());
    *names = device_list.data();
    return failure;
}

uint32_t ginrose_dlssg_init(VkInstance instance, VkPhysicalDevice physical, VkDevice device,
                            PFN_vkGetInstanceProcAddr instance_proc,
                            PFN_vkGetDeviceProcAddr device_proc, const char *log) {
    std::lock_guard<std::mutex> lock(ngx);
    if (log) {
        log_dir = widen(log);
    }
    NVSDK_NGX_Result result = NVSDK_NGX_VULKAN_Init_with_ProjectID(
        PROJECT_ID, NVSDK_NGX_ENGINE_TYPE_CUSTOM, ENGINE_VERSION, log_dir.c_str(), instance,
        physical, device, instance_proc, device_proc, common_info(), NVSDK_NGX_Version_API);
    if (NVSDK_NGX_FAILED(result)) {
        return outcome(result);
    }
    if (used & GINROSE_DLSS_FRAMES) {
        result = NVSDK_NGX_VULKAN_GetCapabilityParameters(&parameters);
        uint32_t failure = NVSDK_NGX_FAILED(result)
                               ? outcome(result)
                               : available(parameters, NVSDK_NGX_Parameter_FrameGeneration_Available,
                                           NVSDK_NGX_Parameter_FrameGeneration_FeatureInitResult);
        if (failure) {
            return failure;
        }
    }
    if (used & GINROSE_DLSS_PICTURE) {
        result = NVSDK_NGX_VULKAN_GetCapabilityParameters(&picture_parameters);
        uint32_t failure = NVSDK_NGX_FAILED(result)
                               ? outcome(result)
                               : available(picture_parameters,
                                           NVSDK_NGX_Parameter_SuperSampling_Available,
                                           NVSDK_NGX_Parameter_SuperSampling_FeatureInitResult);
        if (failure) {
            return failure;
        }
        // K is the transformer model, DLSS 4's.
        for (const char *mode : {NVSDK_NGX_Parameter_DLSS_Hint_Render_Preset_DLAA,
                                 NVSDK_NGX_Parameter_DLSS_Hint_Render_Preset_Quality}) {
            NVSDK_NGX_Parameter_SetUI(picture_parameters, mode,
                                      NVSDK_NGX_DLSS_Hint_Render_Preset_K);
        }
    }
    return 0;
}

uint32_t ginrose_dlssg_create(VkCommandBuffer commands, uint32_t width, uint32_t height,
                              VkFormat backbuffer, void **feature) {
    std::lock_guard<std::mutex> lock(ngx);
    NVSDK_NGX_DLSSG_Create_Params create{};
    create.Width = width;
    create.Height = height;
    create.NativeBackbufferFormat = backbuffer;
    create.RenderWidth = width;
    create.RenderHeight = height;
    NVSDK_NGX_Handle *handle = nullptr;
    NVSDK_NGX_Result result = NGX_VK_CREATE_DLSSG(commands, 1, 1, &handle, parameters, &create);
    *feature = handle;
    return outcome(result);
}

uint32_t ginrose_dlssg_evaluate(void *feature, VkCommandBuffer commands,
                                const ginrose_dlssg_frame *frame) {
    std::lock_guard<std::mutex> lock(ngx);
    NVSDK_NGX_Resource_VK backbuffer = resource(frame->backbuffer, false);
    NVSDK_NGX_Resource_VK depth = resource(frame->depth, false);
    NVSDK_NGX_Resource_VK motion = resource(frame->motion, false);
    NVSDK_NGX_Resource_VK hudless = resource(frame->hudless, false);
    NVSDK_NGX_Resource_VK output = resource(frame->output, true);
    NVSDK_NGX_VK_DLSSG_Eval_Params eval{};
    eval.pBackbuffer = &backbuffer;
    eval.pDepth = &depth;
    eval.pMVecs = &motion;
    eval.pHudless = frame->hudless.image != VK_NULL_HANDLE ? &hudless : nullptr;
    eval.pOutputInterpFrame = &output;

    NVSDK_NGX_DLSSG_Opt_Eval_Params opt{};
    copy_matrix(opt.cameraViewToClip, frame->view_to_clip);
    copy_matrix(opt.clipToCameraView, frame->clip_to_view);
    copy_matrix(opt.clipToPrevClip, frame->clip_to_prev_clip);
    copy_matrix(opt.prevClipToClip, frame->prev_clip_to_clip);
    for (int r = 0; r < 4; r++) {
        opt.clipToLensClip[r][r] = 1.0f;
    }
    // Rosemary's vectors are in pixels.
    opt.mvecScale[0] = 1.0f / static_cast<float>(frame->motion.width);
    opt.mvecScale[1] = 1.0f / static_cast<float>(frame->motion.height);
    std::memcpy(opt.cameraPos, frame->camera_position, sizeof opt.cameraPos);
    std::memcpy(opt.cameraUp, frame->camera_up, sizeof opt.cameraUp);
    std::memcpy(opt.cameraRight, frame->camera_right, sizeof opt.cameraRight);
    std::memcpy(opt.cameraFwd, frame->camera_forward, sizeof opt.cameraFwd);
    opt.cameraNear = frame->camera_near;
    opt.cameraFar = frame->camera_far;
    opt.cameraFOV = frame->camera_fov;
    opt.cameraAspectRatio = frame->aspect_ratio;
    opt.depthInverted = frame->depth_inverted != 0;
    opt.cameraMotionIncluded = true;
    opt.reset = frame->reset != 0;
    opt.multiFrameCount = frame->multi_frame_count ? frame->multi_frame_count : 1;
    opt.multiFrameIndex = frame->multi_frame_index ? frame->multi_frame_index : 1;
    opt.mvecsSubrectSize = size_of(frame->motion);
    opt.depthSubrectSize = size_of(frame->depth);
    opt.hudLessSubrectSize = size_of(frame->hudless);
    opt.backbufferSubrectSize = size_of(frame->backbuffer);
    opt.outputInterpSubrectSize = size_of(frame->output);

    NVSDK_NGX_Result result = NGX_VK_EVALUATE_DLSSG(
        commands, static_cast<NVSDK_NGX_Handle *>(feature), parameters, &eval, &opt);
    last_result = static_cast<uint32_t>(result);
    if (NVSDK_NGX_FAILED(result)) {
        failed++;
        return outcome(result);
    }
    evaluated++;
    return 0;
}

uint32_t ginrose_dlss_picture_create(VkCommandBuffer commands, uint32_t width, uint32_t height,
                                     uint32_t output_width, uint32_t output_height,
                                     uint32_t depth_inverted, void **feature) {
    std::lock_guard<std::mutex> lock(ngx);
    bool same = width == output_width && height == output_height;
    NVSDK_NGX_DLSS_Create_Params create{};
    create.Feature.InWidth = width;
    create.Feature.InHeight = height;
    create.Feature.InTargetWidth = output_width;
    create.Feature.InTargetHeight = output_height;
    create.Feature.InPerfQualityValue =
        same ? NVSDK_NGX_PerfQuality_Value_DLAA : NVSDK_NGX_PerfQuality_Value_MaxQuality;
    create.InFeatureCreateFlags = NVSDK_NGX_DLSS_Feature_Flags_MVLowRes;
    if (depth_inverted) {
        create.InFeatureCreateFlags |= NVSDK_NGX_DLSS_Feature_Flags_DepthInverted;
    }
    NVSDK_NGX_Handle *handle = nullptr;
    NVSDK_NGX_Result result =
        NGX_VULKAN_CREATE_DLSS_EXT(commands, 1, 1, &handle, picture_parameters, &create);
    *feature = handle;
    return outcome(result);
}

uint32_t ginrose_dlss_picture_evaluate(void *feature, VkCommandBuffer commands,
                                       const ginrose_dlss_picture *picture) {
    std::lock_guard<std::mutex> lock(ngx);
    NVSDK_NGX_Resource_VK color = resource(picture->color, false);
    NVSDK_NGX_Resource_VK depth = resource(picture->depth, false);
    NVSDK_NGX_Resource_VK motion = resource(picture->motion, false);
    NVSDK_NGX_Resource_VK output = resource(picture->output, true);
    NVSDK_NGX_VK_DLSS_Eval_Params eval{};
    eval.Feature.pInColor = &color;
    eval.Feature.pInOutput = &output;
    eval.pInDepth = &depth;
    eval.pInMotionVectors = &motion;
    eval.InJitterOffsetX = picture->jitter_x;
    eval.InJitterOffsetY = picture->jitter_y;
    eval.InRenderSubrectDimensions = size_of(picture->color);
    eval.InReset = picture->reset != 0;
    eval.InMVScaleX = 1.0f;
    eval.InMVScaleY = 1.0f;
    return outcome(NGX_VULKAN_EVALUATE_DLSS_EXT(commands, static_cast<NVSDK_NGX_Handle *>(feature),
                                                picture_parameters, &eval));
}

uint32_t ginrose_dlssg_multi_frame_max(void) {
    std::lock_guard<std::mutex> lock(ngx);
    unsigned int most = 0;
    if (parameters) {
        NVSDK_NGX_Parameter_GetUI(parameters, NVSDK_NGX_DLSSG_Parameter_MultiFrameCountMax, &most);
    }
    return most > 1 ? most : 1;
}

void ginrose_dlssg_stats_get(ginrose_dlssg_stats *stats) {
    stats->evaluated = evaluated;
    stats->failed = failed;
    stats->last_result = last_result;
}

void ginrose_dlssg_release(void *feature) {
    if (feature) {
        std::lock_guard<std::mutex> lock(ngx);
        NVSDK_NGX_VULKAN_ReleaseFeature(static_cast<NVSDK_NGX_Handle *>(feature));
    }
}

void ginrose_dlssg_shutdown(VkDevice device) {
    std::lock_guard<std::mutex> lock(ngx);
    for (NVSDK_NGX_Parameter **made : {&parameters, &picture_parameters}) {
        if (*made) {
            NVSDK_NGX_VULKAN_DestroyParameters(*made);
            *made = nullptr;
        }
    }
    NVSDK_NGX_VULKAN_Shutdown1(device);
}

} // extern "C"

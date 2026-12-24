#include "font_decode.h"
#include <napi/native_api.h>
#include <native_drawing/drawing_font_collection.h>
#include <native_drawing/drawing_register_font.h>
#include <rawfile/raw_file_manager.h>
#include <new>

namespace {
struct Face {
    const char* file;
    const char* family;
    size_t length;
};
constexpr Face wenKai {"LXGWWenKai-Regular.br", "LXGW WenKai", 25928940};
constexpr Face mochiMono {"MochiMono-Regular.br", "Mochi Mono", 8811632};

struct Job {
    const Face& face;
    NativeResourceManager* resources;
    napi_async_work work = nullptr;
    napi_deferred result = nullptr;
    std::unique_ptr<uint8_t[]> bytes;
    ~Job() {
        OH_ResourceManager_ReleaseNativeResourceManager(resources);
    }
};

void DecodeFont(napi_env, void* context) {
    auto& job = *static_cast<Job*>(context);
    using File = std::unique_ptr<RawFile, decltype(&OH_ResourceManager_CloseRawFile)>;
    File file(OH_ResourceManager_OpenRawFile(job.resources, job.face.file), OH_ResourceManager_CloseRawFile);
    if (!file) return;
    long remaining = OH_ResourceManager_GetRawFileSize(file.get());
    if (remaining <= 0 || remaining > 16 * 1024 * 1024) return;
    auto read = [&](uint8_t* out, size_t length) {
        if (remaining == 0) return 0;
        const int count = OH_ResourceManager_ReadRawFile(file.get(), out, length);
        if (count <= 0 || count > remaining) return -1;
        remaining -= count;
        return count;
    };
    std::unique_ptr<uint8_t[]> bytes(new (std::nothrow) uint8_t[job.face.length]);
    if (bytes && app_fonts::Decode(read, bytes.get(), job.face.length)) job.bytes = std::move(bytes);
}

// Mutate the same global collection that ArkUI uses, on its calling thread.
void Register(napi_env env, napi_status status, void* context) {
    std::unique_ptr<Job> job(static_cast<Job*>(context));
    const bool ok = status == napi_ok && job->bytes &&
        OH_Drawing_RegisterFontBuffer(OH_Drawing_GetFontCollectionGlobalInstance(),
            job->face.family, job->bytes.get(), job->face.length) == 0;
    napi_value value = nullptr;
    napi_get_boolean(env, ok, &value);
    napi_resolve_deferred(env, job->result, value);
    napi_delete_async_work(env, job->work);
}
}

napi_value LoadFont(napi_env env, napi_callback_info info) {
    size_t count = 2;
    napi_value args[2], name, promise;
    bool mochi = false;
    if (napi_get_cb_info(env, info, &count, args, nullptr, nullptr) != napi_ok || count != 2 ||
        napi_get_value_bool(env, args[1], &mochi) != napi_ok) {
        napi_throw_type_error(env, nullptr, "Expected a resource manager and font choice");
        return nullptr;
    }
    auto* manager = OH_ResourceManager_InitNativeResourceManager(env, args[0]);
    if (!manager) {
        napi_throw_error(env, nullptr, "Missing application resources");
        return nullptr;
    }
    std::unique_ptr<Job> job(new Job{mochi ? mochiMono : wenKai, manager});
    if (napi_create_string_utf8(env, "LoadFont", NAPI_AUTO_LENGTH, &name) != napi_ok ||
        napi_create_promise(env, &job->result, &promise) != napi_ok ||
        napi_create_async_work(env, nullptr, name, DecodeFont, Register, job.get(), &job->work) != napi_ok ||
        napi_queue_async_work(env, job->work) != napi_ok) {
        if (job->work) napi_delete_async_work(env, job->work);
        napi_throw_error(env, nullptr, "Unable to schedule font loading");
        return nullptr;
    }
    job.release();
    return promise;
}

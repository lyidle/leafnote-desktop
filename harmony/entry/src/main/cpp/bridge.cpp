#include <napi/native_api.h>
#include <cstdint>
#include <string>

extern "C" char* app_request(const char*, const char*, const char*, int64_t);
extern "C" void app_release(char*);

napi_value LoadFont(napi_env env, napi_callback_info info);

namespace {
bool Read(napi_env env, napi_value value, std::string& out, size_t limit) {
    size_t size = 0;
    if (napi_get_value_string_utf8(env, value, nullptr, 0, &size) != napi_ok || size > limit) {
        return false;
    }
    out.resize(size + 1);
    if (napi_get_value_string_utf8(env, value, out.data(), out.size(), &size) != napi_ok) {
        return false;
    }
    out.resize(size);
    return out.find('\0') == std::string::npos;
}

napi_value Request(napi_env env, napi_callback_info info) {
    size_t count = 4;
    napi_value args[4];
    int64_t number = 0;
    std::string op, a, b;
    constexpr size_t limit = 4 * 1024 * 1024;
    if (napi_get_cb_info(env, info, &count, args, nullptr, nullptr) != napi_ok || count != 4 ||
        !Read(env, args[0], op, 32) || !Read(env, args[1], a, limit) || !Read(env, args[2], b, limit) ||
        napi_get_value_int64(env, args[3], &number) != napi_ok) {
        napi_throw_type_error(env, nullptr, "Invalid native request");
        return nullptr;
    }
    char* response = app_request(op.c_str(), a.c_str(), b.c_str(), number);
    if (!response) {
        napi_throw_error(env, nullptr, "Request failed");
        return nullptr;
    }
    napi_value value = nullptr;
    napi_status status = napi_create_string_utf8(env, response, NAPI_AUTO_LENGTH, &value);
    app_release(response);
    if (status != napi_ok) {
        napi_throw_error(env, nullptr, "Invalid native result");
        return nullptr;
    }
    return value;
}

napi_value Init(napi_env env, napi_value exports) {
    const napi_property_descriptor methods[] = {
        {"request", nullptr, Request, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"loadFont", nullptr, LoadFont, nullptr, nullptr, nullptr, napi_default, nullptr}
    };
    napi_define_properties(env, exports, 2, methods);
    return exports;
}

napi_module module = {1, 0, nullptr, Init, "nativeapp", nullptr, {nullptr}};
}

extern "C" __attribute__((constructor)) void RegisterNativeApp() {
    napi_module_register(&module);
}

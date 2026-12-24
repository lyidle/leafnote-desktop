#pragma once

#include <brotli/decode.h>
#include <cstdint>
#include <memory>

namespace app_fonts {
// Bound decoded size and stream from the HAP into a single final allocation.
// A partial/trailing stream must never reach the system typeface parser.
template<class Read>
bool Decode(Read read, uint8_t* output, size_t length) {
    using State = std::unique_ptr<BrotliDecoderState, decltype(&BrotliDecoderDestroyInstance)>;
    State decoder(BrotliDecoderCreateInstance(nullptr, nullptr, nullptr), BrotliDecoderDestroyInstance);
    if (!decoder) return false;
    uint8_t input[32768];
    size_t available = 0;
    const uint8_t* next = nullptr;
    while (true) {
        if (available == 0) {
            const auto count = read(input, sizeof(input));
            if (count <= 0 || static_cast<size_t>(count) > sizeof(input)) return false;
            next = input;
            available = static_cast<size_t>(count);
        }
        const auto status = BrotliDecoderDecompressStream(decoder.get(), &available, &next, &length, &output, nullptr);
        if (status == BROTLI_DECODER_RESULT_SUCCESS) {
            return length == 0 && available == 0 && read(input, 1) == 0;
        }
        if (status != BROTLI_DECODER_RESULT_NEEDS_MORE_INPUT || available != 0) return false;
    }
}
}

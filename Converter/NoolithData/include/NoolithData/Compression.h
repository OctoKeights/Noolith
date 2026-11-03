#pragma once

// Low-level codecs used by X-Ray archives.
// Ported from OpenXRay (xrCore/LzHuf.cpp, xrCore/Crypto/trivial_encryptor.cpp, xrCore/crc32.cpp).
// OpenXRay modifications and new code are MIT licensed; see THIRD_PARTY.md.

#include <cstddef>
#include <cstdint>
#include <optional>
#include <vector>

namespace noolith
{
using Bytes = std::vector<std::uint8_t>;

// LZHuf (LZSS + adaptive Huffman). Used for archive file tables.
// Returns nothing if the stream is invalid or would decode to more than maxOutput bytes.
std::optional<Bytes> LzHufDecompress(const std::uint8_t* data, std::size_t size, std::size_t maxOutput);

// LZO1X. Used for individual files inside archives.
// Returns nothing if the stream is corrupt or doesn't produce exactly expectedSize bytes.
std::optional<Bytes> Lzo1xDecompress(const std::uint8_t* data, std::size_t size, std::size_t expectedSize);

// Byte-substitution cipher protecting SoC archive file tables.
enum class XrKey
{
    Worldwide,
    Russian
};
void TrivialDecrypt(std::uint8_t* data, std::size_t size, XrKey key);

// Standard CRC-32 (same as zlib), as stored in archive file tables.
std::uint32_t Crc32(const std::uint8_t* data, std::size_t size);
} // namespace noolith

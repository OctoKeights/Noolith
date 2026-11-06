#pragma once

// X-Ray skeletal animations (.omf files, or motions embedded in skinned .ogf models) and the
// Noolith .nanim file. Based on OpenXRay xrCore/Animation/SkeletonMotions.cpp and
// Layers/xrRender/AnimationKeyCalculate.h (MIT, OpenXRay contributors).
//
// .nanim layout (little-endian); keep in sync with the Unreal loader and bump kNanimVersion:
//   u32 magic "NANM", u32 version, f32 framesPerSecond, u32 trackCount, u32 motionCount
//   track names[trackCount]                       str (bone names, lower case)
//   u32 partCount, parts[partCount]:              str name, u32 count, u32 track[count]  (version 2)
//   motions[motionCount]:
//     str name, u32 frameCount, u32 flags, f32 speed, f32 power, f32 accrue, f32 falloff,
//     u16 partOrBone (the partition a motion plays on, 0xFFFF = all; an FX motion: its bone), u16 reserved
//     per track: u32 rotationKeys (1 = constant), f32 quat[4] * rotationKeys (x, y, z, w; Unreal space),
//                u32 translationKeys (1 = constant), f32 pos[3] * translationKeys (cm; Unreal space)
//   strings: u16 byte length + UTF-8 bytes
// Key values are bone-local (relative to the parent bone), like MeshBone bind poses.

#include "NoolithData/Compression.h"

#include <array>
#include <cstdint>
#include <string>
#include <vector>

namespace noolith
{
class ByteReader;

constexpr std::uint32_t kNanimMagic = 0x4D4E414E; // "NANM"
constexpr std::uint32_t kNanimVersion = 2;
constexpr float kXrayAnimationFps = 30.0f;

// CMotionDef flags (esm*)
enum MotionFlags : std::uint32_t
{
    MotionFx = 1u << 0,
    MotionStopAtEnd = 1u << 1,
    MotionNoMix = 1u << 2,
    MotionSyncPart = 1u << 3,
    MotionUseFootSteps = 1u << 4,
    MotionRootMover = 1u << 5,
    MotionIdle = 1u << 6,
    MotionUseWeaponBone = 1u << 7,
};

struct AnimationTrack
{
    std::vector<std::array<float, 4>> rotations;    // Unreal-space quaternions (x, y, z, w)
    std::vector<std::array<float, 3>> translations; // Unreal space, cm
};

struct AnimationMotion
{
    std::string name;
    std::uint32_t frames = 0;
    std::uint32_t flags = 0;
    float speed = 1, power = 1, accrue = 2, falloff = 2;
    std::uint16_t partOrBone = 0;
    std::vector<AnimationTrack> tracks; // one per AnimationSet::tracks entry
};

struct AnimationPart
{
    std::string name;
    std::vector<std::string> bones;
};

struct AnimationSet
{
    std::vector<std::string> tracks;    // bone name for each track
    std::vector<AnimationPart> parts;   // bone partitions (e.g. torso / legs) used for blending
    std::vector<AnimationMotion> motions;
};

// Reads motions from an .omf file or a skinned .ogf (OGF_S_SMPARAMS + OGF_S_MOTIONS).
// Returns an empty set if the data has none. Throws std::runtime_error on corrupt data.
AnimationSet ReadMotions(const Bytes& file);

Bytes WriteNanim(const AnimationSet& set);

// X-Ray quaternion (x, y, z, w) -> Unreal-space quaternion.
std::array<float, 4> XrayQuatToUnreal(const float q[4]);
} // namespace noolith

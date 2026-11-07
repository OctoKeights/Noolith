#pragma once

// The games' day/night cycle and weather, as X-Ray's CEnvironment (OpenXRay xrEngine/Environment.cpp,
// Environment_misc.cpp) reads and blends them. Plain C++, no Unreal: X-Ray space (x right, y up,
// z forward), X-Ray units (metres, radians, seconds since midnight). The game module turns the
// result into Unreal's lights, fog and sky.
//
// Reading (WeatherConfigs), from a game's config folder ("configs" or "config"):
//  - Call of Pripyat: environment/weathers/<name>.ltx, one [hh:mm:ss] section per hour
//    (CEnvironment::load_weathers, CoP style);
//  - Shadow of Chernobyl / Clear Sky: [weathers] in weathers/environment.ltx (and the files it
//    #includes), "name = cycle section", whose lines are "hh:mm:ss = hour section" (ShoC style);
//  - Call of Pripyat's dynamic weather chances (environment/dynamic_weather_graphs.ltx);
//  - the ambient sound sets the hours name (CEnvAmbient::load, SSndChannel::load);
//  - the game clock of alife.ltx (time_factor, start_time).
// Blending (WeatherCycle): CEnvironment::SelectEnvs / TimeWeight / CEnvDescriptorMixer::lerp, with
// the sun from CEnvDescriptorMixer::calculate_dynamic_sun_dir.
// Not here: the levels' environment modifiers (level.env_mod, CEnvModifier) and weather effects
// (CEnvironment::SetWeatherFX).

#include "NoolithData/Export.h"
#include "NoolithData/Ini.h"

#include <string>
#include <utility>
#include <vector>

namespace noolith
{
// X-Ray's DAY_LENGTH (Environment.h).
constexpr float kWeatherDayLength = 86400.0f;

// X-Ray's Fvector3: a colour (x, y, z = r, g, b) or a direction in X-Ray space.
struct WeatherVec3
{
    float x = 0, y = 0, z = 0;
};
// Fvector4: clouds_color (r, g, b, a = cover).
struct WeatherVec4
{
    float x = 0, y = 0, z = 0, w = 0;
};

// One hour of a weather: CEnvDescriptor, as CEnvDescriptor::load reads it. Lines the game requires
// but a config lacks are left at the defaults below.
struct WeatherKey
{
    float time = 0;           // exec_time: seconds since midnight, from the "hh:mm:ss" name
    WeatherVec3 sunColor;     // sun_color
    WeatherVec3 hemiColor;    // hemisphere_color (or hemi_color)
    WeatherVec3 ambientColor; // ambient_color (CoP) / ambient (older games)
    WeatherVec3 skyColor;     // sky_color, halved for ShoC-style weathers as X-Ray does
    WeatherVec3 fogColor;     // fog_color
    float fogDensity = 0;     // fog_density
    float fogDistance = 1000; // fog_distance (metres)
    float farPlane = 400;     // far_plane (metres)
    float rainDensity = 0;    // rain_density, 0..1
    float skyRotation = 0;    // sky_rotation (radians)
    float cloudsRotation = 0; // clouds_rotation (radians), sky_rotation if missing
    WeatherVec4 cloudsColor;  // clouds_color: rgb x 0.5 x the fifth value (multiplier), w as given
    float sunAzimuth = 0;     // sun_azimuth (radians, from 0..360 degrees): turns the dynamic sun
    // sun_dir (ShoC/CS: "pitch, heading" in degrees) gives the hour its own fixed sun; CoP's
    // sun_altitude/sun_longitude are read into sunDir too, but it uses the dynamic sun.
    bool ownSunDir = false;
    WeatherVec3 sunDir{0, -1, 0}; // towards the ground
    std::string skyTexture;       // sky_texture, e.g. "sky\\sky_14_cube"
    std::string cloudsTexture;    // clouds_texture, e.g. "sky\\sky_oblaka"
    std::string ambient;          // the ambient sound set: "ambient" (CoP) / "env_ambient" (older games), lower case
};

// One of an ambient set's sound channels (CEnvAmbient::SSndChannel): random sounds around the
// listener.
struct WeatherSoundChannel
{
    std::vector<std::string> sounds; // sounds
    float minDistance = 10;          // sound_dist / min_distance (metres)
    float maxDistance = 50;          // sound_dist / max_distance
    int period[4] = {0, 0, 0, 0};    // ms: the first sound after [0]..[1], then every [2]..[3]
};

// Call of Pripyat's dynamic weather chances: (weather, chance).
using WeatherChances = std::vector<std::pair<std::string, float>>;

// The game clock (alife.ltx [alife]).
struct GameClock
{
    float timeFactor = 10;           // time_factor: game seconds per real second
    float startTime = 9.0f * 3600.0f; // start_time
};

// "9:00:00" or "21:30" -> seconds since midnight; false if it isn't a time.
NOOLITH_DATA_API bool ParseGameTime(const std::string& text, float& seconds);

// Fvector::setHP(heading, pitch): the direction with that heading and pitch (radians).
NOOLITH_DATA_API WeatherVec3 DirectionFromHP(float heading, float pitch);

// CEnvDescriptorMixer::calculate_dynamic_sun_dir: the sun's real position at the game time
// (seconds), at the Zone (latitude 50.27, longitude -30.4 as in the game), turned by azimuth
// (radians). blend: the sun's colour fades out below 1..3 degrees of elevation.
NOOLITH_DATA_API WeatherVec3 DynamicSunDirection(float gameTime, float azimuth, float& blend);

// CEnvironment::TimeWeight: how far val is from min to max (times of day, wrapping at midnight);
// 0 outside.
NOOLITH_DATA_API float WeatherTimeWeight(float val, float minTime, float maxTime);

// The weather at a moment: CEnvDescriptorMixer after lerp.
struct WeatherMix
{
    float time = 0; // the game time it is for
    WeatherVec3 sunColor;   // faded near the horizon when the sun is dynamic
    WeatherVec3 sunDir{0, -1, 0}; // the way the sunlight goes (y < 0)
    WeatherVec3 hemiColor;
    WeatherVec3 ambientColor;
    WeatherVec3 skyColor;
    WeatherVec3 fogColor;
    float fogDensity = 0;
    float fogDistance = 1000;
    float fogNear = 0; // (1 - fog_density) * 0.85 * fog_distance: X-Ray's fog starts here (metres)
    float fogFar = 0;  // 0.99 * fog_distance: and is full here
    float farPlane = 400;
    float rainDensity = 0;
    float skyRotation = 0;
    float cloudsRotation = 0;
    WeatherVec4 cloudsColor;
    float sunAzimuth = 0;
    // The two hours' sky cube maps and cloud textures, mixed by blend (X-Ray draws both when both
    // hours name one; otherwise the nearer hour's is in both).
    std::string skyTexture[2];
    std::string cloudsTexture[2];
    float blend = 0;
    // The nearer hour's ambient set. (X-Ray draws it at random each frame with the blend as the
    // chance: the same thing, without switching back and forth.)
    std::string ambient;
};

// CEnvironment's weather state: the current weather and the two hours it is blending between.
// Weather changes made with forced = false keep the hours being blended, and the new weather's take
// over as the clock passes the next one (CEnvironment::SelectEnvs): the weather turns over an hour.
class WeatherCycle
{
public:
    // CEnvironment::SetWeather. keys: sorted by time (WeatherConfigs::Load), at least one.
    // forced: at once; otherwise over to the new weather from its next hour.
    NOOLITH_DATA_API void SetWeather(const std::string& name, std::vector<WeatherKey> keys, bool forced);
    // CEnvironment::Invalidate: the hours are chosen again (after the clock jumps).
    void Invalidate() { selected = false; }

    const std::string& Name() const { return name; }
    bool HasWeather() const { return !keys.empty(); }
    const std::vector<WeatherKey>& Keys() const { return keys; }

    // CEnvironment::lerp at a game time (seconds since midnight): the hours around it
    // (SelectEnvs), their weight (TimeWeight) and the blend (CEnvDescriptorMixer::lerp). The sun is
    // the hours' own sun_dir if both have one (Shadow of Chernobyl, Clear Sky), otherwise the
    // dynamic sun (Call of Pripyat, OpenXRay's dynamic_sun_dir). Without a weather: the defaults.
    NOOLITH_DATA_API WeatherMix Evaluate(float gameTime);

private:
    void Select(float gameTime);

    std::string name;
    std::vector<WeatherKey> keys;
    WeatherKey current[2]; // Current[0], Current[1]: copies (they can be from the previous weather)
    bool selected = false;
};

// A game's weather configs, read once.
class WeatherConfigs
{
public:
    WeatherConfigs() = default;
    // configDir: the game's config folder on disk (UTF-8).
    NOOLITH_DATA_API explicit WeatherConfigs(const std::string& configDir);

    // The weathers of both formats, lower case, sorted (CEnvironment::WeatherCycles is a map).
    NOOLITH_DATA_API std::vector<std::string> Names() const;
    // A weather's hours, sorted by time (CEnvironment::load_weathers + CEnvDescriptor::load);
    // empty if there is no such weather. ShoC style first, then CoP style. Case-insensitive.
    NOOLITH_DATA_API std::vector<WeatherKey> Load(const std::string& name) const;

    // Call of Pripyat's dynamic weather: [dynamic_default] of environment/dynamic_weather_graphs.ltx,
    // "state = chance", as (weather, chance): the state "clear" is the weather default_clear (as
    // level_weathers.script names it), or "clear" itself if only that exists. States with no
    // weather are left out. Empty in the older games.
    NOOLITH_DATA_API WeatherChances DynamicWeatherGraph() const;

    // The sound channels of an ambient set (CEnvAmbient::load): CoP's environment/ambients.ltx and
    // sound_channels.ltx, or the older games' sections in weathers/environment.ltx, where the
    // ambient section can be its own channel (Shadow of Chernobyl).
    NOOLITH_DATA_API std::vector<WeatherSoundChannel> AmbientChannels(const std::string& ambient) const;

    // alife.ltx: the game clock.
    NOOLITH_DATA_API GameClock Clock() const;

private:
    std::string NewStyleFile(const std::string& name) const;

    std::string configDir;
    Ini oldStyle;      // weathers/environment.ltx (ShoC, CS)
    Ini ambients;      // environment/ambients.ltx (CoP)
    Ini soundChannels; // environment/sound_channels.ltx (CoP)
    std::vector<std::string> newStyleFiles; // environment/weathers/*.ltx
};

// level_weathers.script get_next_state: one of the graph's weathers by its chance. random: 0..1.
// (The script picks the next state an hour ahead; with chances that don't depend on the current
// state that makes no difference, so the pick is made on the hour itself.) nullptr if empty.
NOOLITH_DATA_API const std::string* PickDynamicWeather(const WeatherChances& graph, float random);

// WeatherManager:update: a new game hour has begun between two times (when the dynamic weather
// picks again).
NOOLITH_DATA_API bool WeatherHourChanged(float previousTime, float time);
} // namespace noolith

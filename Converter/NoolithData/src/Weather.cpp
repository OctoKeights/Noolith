#include "NoolithData/Weather.h"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstdlib>

namespace noolith
{
namespace
{
constexpr float kPi = 3.14159265358979323846f;
constexpr float kEps = 0.0000100f; // X-Ray's EPS

float DegToRad(float degrees) { return degrees * (kPi / 180.0f); }

const std::string* Str(const Ini::Section& s, const char* line)
{
    const Ini::Item* item = s.Find(line);
    return item && item->hasValue ? &item->value : nullptr;
}

bool Has(const Ini::Section& s, const char* line) { return s.Find(line) != nullptr; }

// sscanf(value, "%f,%f,...") as CInifile's r_fvector*: the numbers read, up to max.
int ScanFloats(const std::string* value, float* out, int max)
{
    if (!value)
        return 0;
    const char* p = value->c_str();
    int n = 0;
    while (n < max)
    {
        char* end = nullptr;
        const float v = std::strtof(p, &end);
        if (end == p)
            break;
        out[n++] = v;
        if (*end != ',')
            break;
        p = end + 1;
    }
    return n;
}

// sscanf(value, "%d,%d,...") as r_ivector*.
int ScanInts(const std::string* value, int* out, int max)
{
    if (!value)
        return 0;
    const char* p = value->c_str();
    int n = 0;
    while (n < max)
    {
        char* end = nullptr;
        const long v = std::strtol(p, &end, 10);
        if (end == p)
            break;
        out[n++] = static_cast<int>(v);
        if (*end != ',')
            break;
        p = end + 1;
    }
    return n;
}

// r_float (atof); fallback if the line is missing.
float Float(const Ini::Section& s, const char* line, float fallback)
{
    const std::string* v = Str(s, line);
    return v ? static_cast<float>(std::atof(v->c_str())) : (Has(s, line) ? 0.0f : fallback);
}

// r_fvector3: missing numbers stay 0.
WeatherVec3 Vec3(const Ini::Section& s, const char* line)
{
    float v[3] = {0, 0, 0};
    ScanFloats(Str(s, line), v, 3);
    return {v[0], v[1], v[2]};
}

std::string String(const Ini::Section& s, const char* line)
{
    const std::string* v = Str(s, line);
    return v ? *v : std::string();
}

WeatherVec3 Lerp(const WeatherVec3& a, const WeatherVec3& b, float f)
{
    return {a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f, a.z + (b.z - a.z) * f};
}

WeatherVec4 Lerp(const WeatherVec4& a, const WeatherVec4& b, float f)
{
    return {a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f, a.z + (b.z - a.z) * f, a.w + (b.w - a.w) * f};
}

float Lerp(float a, float b, float f) { return (1 - f) * a + f * b; }

WeatherVec3 Normalize(const WeatherVec3& v)
{
    const float length = std::sqrt(v.x * v.x + v.y * v.y + v.z * v.z);
    return length > 1e-12f ? WeatherVec3{v.x / length, v.y / length, v.z / length} : WeatherVec3{0, -1, 0};
}

// CEnvDescriptor::load. oldStyle: a ShoC/CS hour section (section given), with the older names.
WeatherKey MakeKey(float time, const Ini::Section& s, bool oldStyle)
{
    WeatherKey key;
    key.time = time;
    key.skyTexture = String(s, "sky_texture");
    key.cloudsTexture = String(s, "clouds_texture");

    // clouds_color = r, g, b, a[, multiplier]: rgb x 0.5 x multiplier (sscanf leaves a missing
    // multiplier at 0: four values give black clouds).
    if (const std::string* clouds = Str(s, "clouds_color"))
    {
        float v[5] = {1, 1, 1, 1, 0};
        ScanFloats(clouds, v, 5);
        key.cloudsColor = {v[0] * 0.5f * v[4], v[1] * 0.5f * v[4], v[2] * 0.5f * v[4], v[3]};
    }

    key.skyColor = Vec3(s, "sky_color");
    if (oldStyle)
    {
        key.skyColor.x *= 0.5f;
        key.skyColor.y *= 0.5f;
        key.skyColor.z *= 0.5f;
    }
    key.skyRotation = Has(s, "sky_rotation") ? DegToRad(Float(s, "sky_rotation", 0)) : 0.0f;
    key.cloudsRotation = Has(s, "clouds_rotation") ? DegToRad(Float(s, "clouds_rotation", 0)) : key.skyRotation;

    key.farPlane = Float(s, "far_plane", key.farPlane);
    key.fogColor = Vec3(s, "fog_color");
    key.fogDensity = Float(s, "fog_density", 0);
    key.fogDistance = Float(s, "fog_distance", key.fogDistance);
    key.rainDensity = std::clamp(Float(s, "rain_density", 0), 0.0f, 1.0f);

    key.hemiColor = Has(s, "hemisphere_color") ? Vec3(s, "hemisphere_color") : Vec3(s, "hemi_color");
    key.sunColor = Vec3(s, "sun_color");
    key.ambientColor = Vec3(s, oldStyle ? "ambient" : "ambient_color");
    key.ambient = Ini::Lower(String(s, oldStyle ? "env_ambient" : "ambient"));

    // sun_dir = pitch, heading (degrees): the hour's own sun; otherwise sun_altitude and
    // sun_longitude, as sun_dir.setHP(deg2rad(y), deg2rad(x)).
    float sun[2] = {0, 0};
    if (Has(s, "sun_dir"))
    {
        ScanFloats(Str(s, "sun_dir"), sun, 2);
        key.ownSunDir = true;
        key.sunDir = DirectionFromHP(DegToRad(sun[1]), DegToRad(sun[0]));
    }
    else if (Has(s, "sun_altitude") || Has(s, "sun_longitude"))
    {
        sun[1] = Float(s, "sun_altitude", 0);
        sun[0] = Float(s, "sun_longitude", 0);
        key.sunDir = DirectionFromHP(DegToRad(sun[1]), DegToRad(sun[0]));
    }

    // sun_azimuth, else openxray.ltx [environment] sun_dir_azimuth (0); clamped to 0..360 degrees.
    key.sunAzimuth = DegToRad(std::clamp(Float(s, "sun_azimuth", 0), 0.0f, 360.0f));
    return key;
}

void SortKeys(std::vector<WeatherKey>& keys)
{
    std::stable_sort(keys.begin(), keys.end(), [](const WeatherKey& a, const WeatherKey& b) { return a.time < b.time; });
}

bool IsDigits(const std::string& s)
{
    return !s.empty() && std::all_of(s.begin(), s.end(), [](unsigned char c) { return std::isdigit(c) != 0; });
}

// CEnvironment::SelectEnv: the first hour at or after the time, else the first.
const WeatherKey& SelectEnv(const std::vector<WeatherKey>& keys, float time)
{
    auto it = std::lower_bound(keys.begin(), keys.end(), time, [](const WeatherKey& k, float t) { return k.time < t; });
    return it == keys.end() ? keys.front() : *it;
}
} // namespace

bool ParseGameTime(const std::string& text, float& seconds)
{
    std::string parts[3];
    int count = 0;
    size_t start = 0;
    while (count < 3)
    {
        const size_t colon = text.find(':', start);
        parts[count++] = text.substr(start, colon == std::string::npos ? std::string::npos : colon - start);
        if (colon == std::string::npos)
            break;
        start = colon + 1;
        if (count == 3)
            return false; // more than three parts
    }
    if (count < 2 || !IsDigits(parts[0]) || !IsDigits(parts[1]) || (count == 3 && !IsDigits(parts[2])))
        return false;
    seconds = static_cast<float>(std::atoi(parts[0].c_str())) * 3600.0f + static_cast<float>(std::atoi(parts[1].c_str())) * 60.0f +
        (count == 3 ? static_cast<float>(std::atoi(parts[2].c_str())) : 0.0f);
    return true;
}

WeatherVec3 DirectionFromHP(float heading, float pitch)
{
    const float ch = std::cos(heading), cp = std::cos(pitch), sh = std::sin(heading), sp = std::sin(pitch);
    return {-cp * sh, sp, cp * ch};
}

WeatherVec3 DynamicSunDirection(float gameTime, float azimuth, float& blend)
{
    float g = (360.0f / 365.25f) * (180.0f + gameTime / kWeatherDayLength);
    g = DegToRad(g);

    // Declination
    const float d = 0.396372f - 22.91327f * std::cos(g) + 4.02543f * std::sin(g) - 0.387205f * std::cos(2 * g) +
        0.051967f * std::sin(2 * g) - 0.154527f * std::cos(3 * g) + 0.084798f * std::sin(3 * g);

    // The time correction for the solar angle
    const float tc = 0.004297f + 0.107029f * std::cos(g) - 1.837877f * std::sin(g) - 0.837378f * std::cos(2 * g) -
        2.340475f * std::sin(2 * g);

    const float longitude = -30.4f; // degrees
    float sha = (gameTime / (kWeatherDayLength / 24) - 12) * 15 + longitude + tc;
    if (sha > 180)
        sha -= 360;
    if (sha < -180)
        sha += 360;

    const float latitudeR = DegToRad(50.27f);
    const float cosSza = std::clamp(std::sin(latitudeR) * std::sin(DegToRad(d)) + std::cos(latitudeR) * std::cos(DegToRad(d)) * std::cos(DegToRad(sha)), -1.0f, 1.0f);
    const float sza = std::acos(cosSza);
    float sea = kPi / 2 - sza;

    float cosAz = 0.0f;
    const float sinSzaCosLat = std::sin(sza) * std::cos(latitudeR);
    if (std::fabs(sinSzaCosLat) >= 0.0000001f) // !fis_zero (EPS_S)
        cosAz = (std::sin(DegToRad(d)) - std::sin(latitudeR) * std::cos(sza)) / sinSzaCosLat;
    cosAz = std::clamp(cosAz, -1.0f, 1.0f);
    float az = std::acos(cosAz) + azimuth;

    const float minElevation = DegToRad(1.0f), fullElevation = DegToRad(3.0f);
    if (sea < minElevation)
        sea = minElevation;
    blend = std::clamp((sea - minElevation) / (fullElevation - minElevation), 0.0f, 1.0f);
    sea = -sea;
    if (sha < 0)
        az = 2 * kPi - az;
    return DirectionFromHP(az, sea);
}

float WeatherTimeWeight(float val, float minTime, float maxTime)
{
    // TimeDiff: from prev to cur, through midnight if need be.
    auto timeDiff = [](float prev, float cur) { return prev > cur ? (kWeatherDayLength - prev) + cur : cur - prev; };
    float weight = 0.0f;
    const float length = timeDiff(minTime, maxTime);
    if (std::fabs(length) >= kEps)
    {
        if (minTime > maxTime)
        {
            if (val >= minTime || val <= maxTime)
                weight = timeDiff(minTime, val) / length;
        }
        else if (val >= minTime && val <= maxTime)
            weight = timeDiff(minTime, val) / length;
        weight = std::clamp(weight, 0.0f, 1.0f);
    }
    return weight;
}

// ---- WeatherCycle -------------------------------------------------------------------------------

void WeatherCycle::SetWeather(const std::string& weatherName, std::vector<WeatherKey> weatherKeys, bool forced)
{
    if (weatherKeys.empty())
        return;
    name = weatherName;
    keys = std::move(weatherKeys);
    if (forced)
        selected = false;
}

void WeatherCycle::Select(float gameTime)
{
    if (!selected)
    {
        // First or forced start: SelectEnvs(envs, e0, e1, gt).
        auto it = std::lower_bound(keys.begin(), keys.end(), gameTime, [](const WeatherKey& k, float t) { return k.time < t; });
        if (it == keys.end())
        {
            current[0] = keys.back();
            current[1] = keys.front();
        }
        else
        {
            current[1] = *it;
            current[0] = it == keys.begin() ? keys.back() : *(it - 1);
        }
        selected = true;
        return;
    }
    // Past the hour being blended to: it becomes the one blended from, and the next comes from the
    // (possibly new) weather.
    bool next;
    if (current[0].time > current[1].time)
        next = gameTime > current[1].time && gameTime < current[0].time; // across midnight
    else
        next = gameTime > current[1].time;
    if (next)
    {
        current[0] = current[1];
        current[1] = SelectEnv(keys, gameTime);
    }
}

WeatherMix WeatherCycle::Evaluate(float gameTime)
{
    WeatherMix m;
    m.time = gameTime;
    if (keys.empty())
        return m;
    Select(gameTime);
    const WeatherKey& a = current[0];
    const WeatherKey& b = current[1];
    const float f = WeatherTimeWeight(gameTime, a.time, b.time);

    m.cloudsColor = Lerp(a.cloudsColor, b.cloudsColor, f);
    m.skyRotation = Lerp(a.skyRotation, b.skyRotation, f);
    m.cloudsRotation = Lerp(a.cloudsRotation, b.cloudsRotation, f);
    m.farPlane = Lerp(a.farPlane, b.farPlane, f);
    m.fogColor = Lerp(a.fogColor, b.fogColor, f);
    m.fogDensity = Lerp(a.fogDensity, b.fogDensity, f);
    m.fogDistance = Lerp(a.fogDistance, b.fogDistance, f);
    m.fogNear = (1.0f - m.fogDensity) * 0.85f * m.fogDistance;
    m.fogFar = 0.99f * m.fogDistance;
    m.rainDensity = Lerp(a.rainDensity, b.rainDensity, f);
    m.skyColor = Lerp(a.skyColor, b.skyColor, f);
    m.ambientColor = Lerp(a.ambientColor, b.ambientColor, f);
    m.hemiColor = Lerp(a.hemiColor, b.hemiColor, f);
    m.sunColor = Lerp(a.sunColor, b.sunColor, f);
    m.sunAzimuth = Lerp(a.sunAzimuth, b.sunAzimuth, f);

    if (a.ownSunDir && b.ownSunDir)
        m.sunDir = Normalize(Lerp(a.sunDir, b.sunDir, f));
    else
    {
        // (X-Ray passes the mixer's exec_time, the hours' times blended: the game time, except
        // between the last hour and midnight, when the blend runs backwards through the day.)
        float blend = 1.0f;
        m.sunDir = DynamicSunDirection(gameTime, m.sunAzimuth, blend);
        m.sunColor.x *= blend;
        m.sunColor.y *= blend;
        m.sunColor.z *= blend;
    }

    m.ambient = f < 0.5f ? a.ambient : b.ambient;
    m.blend = f;
    auto pair = [f](const std::string& x, const std::string& y, std::string out[2]) {
        if (!x.empty() && !y.empty())
        {
            out[0] = x;
            out[1] = y;
        }
        else
            out[0] = out[1] = f < 0.5f ? x : y;
    };
    pair(a.skyTexture, b.skyTexture, m.skyTexture);
    pair(a.cloudsTexture, b.cloudsTexture, m.cloudsTexture);
    return m;
}

// ---- WeatherConfigs -----------------------------------------------------------------------------

WeatherConfigs::WeatherConfigs(const std::string& folder) : configDir(folder)
{
    std::replace(configDir.begin(), configDir.end(), '\\', '/');
    if (!configDir.empty() && configDir.back() == '/')
        configDir.pop_back();
    ambients = LoadIniFile(configDir + "/environment/ambients.ltx");
    soundChannels = LoadIniFile(configDir + "/environment/sound_channels.ltx");
    newStyleFiles = IniListDiskFiles(configDir + "/environment/weathers", "*.ltx");
    // Call of Pripyat still ships the older games' weathers\environment.ltx, but its system.ltx
    // doesn't include it and CEnvironment reads only $game_weathers$: with weathers there, the old
    // list (whose "default" names a sky Call of Pripyat doesn't have) isn't read.
    if (newStyleFiles.empty())
        oldStyle = LoadIniFile(configDir + "/weathers/environment.ltx");
}

std::string WeatherConfigs::NewStyleFile(const std::string& weather) const
{
    const std::string wanted = Ini::Lower(weather) + ".ltx";
    for (const std::string& file : newStyleFiles)
        if (Ini::Lower(file) == wanted)
            return configDir + "/environment/weathers/" + file;
    return std::string();
}

std::vector<std::string> WeatherConfigs::Names() const
{
    std::vector<std::string> names;
    if (const Ini::Section* list = oldStyle.FindSection("weathers"))
        for (const Ini::Item& item : list->data)
            names.push_back(Ini::Lower(item.name));
    for (const std::string& file : newStyleFiles)
        if (file.size() > 4)
            names.push_back(Ini::Lower(file.substr(0, file.size() - 4)));
    std::sort(names.begin(), names.end());
    names.erase(std::unique(names.begin(), names.end()), names.end());
    return names;
}

std::vector<WeatherKey> WeatherConfigs::Load(const std::string& weather) const
{
    std::vector<WeatherKey> keys;
    const std::string wanted = Ini::Lower(weather);

    // ShoC style: [weathers] name = cycle section; its lines: hh:mm:ss = hour section.
    if (const Ini::Section* list = oldStyle.FindSection("weathers"))
        for (const Ini::Item& item : list->data)
            if (Ini::Lower(item.name) == wanted && item.hasValue)
            {
                if (const Ini::Section* cycle = oldStyle.FindSection(item.value))
                    for (const Ini::Item& hour : cycle->data)
                    {
                        float time = 0;
                        const Ini::Section* section = hour.hasValue ? oldStyle.FindSection(hour.value) : nullptr;
                        if (section && ParseGameTime(hour.name, time))
                            keys.push_back(MakeKey(time, *section, true));
                    }
                break;
            }

    // CoP style: one file per weather, one [hh:mm:ss] section per hour.
    if (keys.empty())
    {
        const std::string file = NewStyleFile(weather);
        if (!file.empty())
        {
            const Ini config = LoadIniFile(file);
            for (const auto& section : config.Sections())
            {
                float time = 0;
                if (ParseGameTime(section->name, time))
                    keys.push_back(MakeKey(time, *section, false));
            }
        }
    }
    SortKeys(keys);
    return keys;
}

WeatherChances WeatherConfigs::DynamicWeatherGraph() const
{
    WeatherChances graph;
    const Ini graphs = LoadIniFile(configDir + "/environment/dynamic_weather_graphs.ltx");
    if (const Ini::Section* states = graphs.FindSection("dynamic_default"))
        for (const Ini::Item& state : states->data)
        {
            const std::string weather = !NewStyleFile("default_" + state.name).empty() ? "default_" + state.name : state.name;
            if (!NewStyleFile(weather).empty())
                graph.emplace_back(Ini::Lower(weather), state.hasValue ? static_cast<float>(std::atof(state.value.c_str())) : 0.0f);
        }
    return graph;
}

std::vector<WeatherSoundChannel> WeatherConfigs::AmbientChannels(const std::string& ambient) const
{
    std::vector<WeatherSoundChannel> channels;
    // CoP: ambients.ltx names channels of sound_channels.ltx; the older games keep both in the
    // weathers' configs (X-Ray: pSettings).
    const Ini::Section* set = ambients.FindSection(ambient);
    if (!set)
        set = oldStyle.FindSection(ambient);
    if (!set)
        return channels;
    auto findChannel = [&](const std::string& name) -> const Ini::Section* {
        for (const Ini* ini : {&soundChannels, &oldStyle, &ambients})
            if (const Ini::Section* s = ini->FindSection(name))
                return s;
        return nullptr;
    };

    // SSndChannel::load
    auto readChannel = [](const Ini::Section& s, WeatherSoundChannel& c) {
        if (Has(s, "sound_dist"))
        {
            float d[2] = {0, 0};
            ScanFloats(Str(s, "sound_dist"), d, 2);
            c.minDistance = std::min(d[0], d[1]);
            c.maxDistance = std::max(d[0], d[1]);
        }
        c.minDistance = Float(s, "min_distance", c.minDistance);
        c.maxDistance = Float(s, "max_distance", c.maxDistance);

        // Pre Clear Sky: sound_period = four seconds; Shadow of Chernobyl: two (first = later);
        // both then period0..3 (seconds) over them. Call of Pripyat: period0..3 in ms.
        auto periodLine = [&s](const char* line, int& value) {
            if (Has(s, line))
                value = std::atoi(String(s, line).c_str());
        };
        int p[4] = {0, 0, 0, 0};
        if (Has(s, "sound_period"))
        {
            if (ScanInts(Str(s, "sound_period"), p, 4) != 4)
            {
                p[0] = p[1] = 0;
                ScanInts(Str(s, "sound_period"), p, 2);
                p[2] = p[0];
                p[3] = p[1];
            }
            periodLine("period0", p[0]);
            periodLine("period1", p[1]);
            periodLine("period2", p[2]);
            periodLine("period3", p[3]);
            for (int& v : p)
                v *= 1000;
        }
        else
        {
            periodLine("period0", p[0]);
            periodLine("period1", p[1]);
            periodLine("period2", p[2]);
            periodLine("period3", p[3]);
        }
        std::copy(p, p + 4, c.period);

        const std::string sounds = String(s, "sounds");
        const uint32_t count = ItemCount(sounds);
        for (uint32_t k = 0; k < count; ++k)
        {
            std::string sound = GetItem(sounds, k);
            if (!sound.empty())
                c.sounds.push_back(std::move(sound));
        }
        return !c.sounds.empty();
    };

    // CEnvAmbient::load: sound_channels (CoP), else snd_channels (pre Clear Sky), else the ambient
    // section is the channel itself (Shadow of Chernobyl: it has "sounds").
    const std::string* list = Str(*set, "sound_channels");
    if (!Has(*set, "sound_channels"))
        list = Str(*set, "snd_channels");
    if (Has(*set, "sound_channels") || Has(*set, "snd_channels"))
    {
        const std::string names = list ? *list : std::string();
        const uint32_t count = ItemCount(names);
        for (uint32_t i = 0; i < count; ++i)
        {
            WeatherSoundChannel channel;
            const Ini::Section* s = findChannel(GetItem(names, i));
            if (s && readChannel(*s, channel))
                channels.push_back(std::move(channel));
        }
    }
    else
    {
        WeatherSoundChannel channel;
        if (readChannel(*set, channel))
            channels.push_back(std::move(channel));
    }
    return channels;
}

GameClock WeatherConfigs::Clock() const
{
    GameClock clock;
    const Ini alife = LoadIniFile(configDir + "/alife.ltx");
    if (const Ini::Section* s = alife.FindSection("alife"))
    {
        clock.timeFactor = Float(*s, "time_factor", clock.timeFactor);
        float start = 0;
        if (const std::string* text = Str(*s, "start_time"); text && ParseGameTime(*text, start))
            clock.startTime = start;
    }
    return clock;
}

const std::string* PickDynamicWeather(const WeatherChances& graph, float random)
{
    if (graph.empty())
        return nullptr;
    float sum = 0;
    for (const auto& state : graph)
        sum += state.second;
    float rnd = random * sum;
    const std::string* next = nullptr;
    for (const auto& state : graph)
    {
        next = &state.first;
        rnd -= state.second;
        if (rnd <= 0)
            break;
    }
    return next;
}

bool WeatherHourChanged(float previousTime, float time)
{
    return static_cast<int>(std::floor(previousTime / 3600.0f)) != static_cast<int>(std::floor(time / 3600.0f));
}
} // namespace noolith

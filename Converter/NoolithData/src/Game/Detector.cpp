#include "NoolithData/Game/Detector.h"

#include "NoolithData/Ini.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <limits>

namespace noolith::game
{
namespace
{
float DetectorFloat(const Ini& ini, const std::string& section, const std::string& line, float fallback)
{
    const std::string* text = ini.ReadString(section, line);
    return text ? static_cast<float>(std::atof(text->c_str())) : fallback;
}
} // namespace

bool DetectorParams::Load(const Ini& system, const std::string& section, DetectorParams& out)
{
    const std::string* cls = system.ReadString(section, "class");
    if (!cls)
        return false;
    out = DetectorParams();
    // The classes' own ranks (CSimpleDetector, CAdvancedDetector, CEliteDetector constructors).
    if (*cls == "DET_SIMP")
    {
        out.kind = DetectorKind::Simple;
        out.rank = 1;
    }
    else if (*cls == "DET_ADVA")
    {
        out.kind = DetectorKind::Advanced;
        out.rank = 2;
    }
    else if (*cls == "DET_ELIT")
    {
        out.kind = DetectorKind::Elite;
        out.rank = 3;
    }
    else if (*cls == "DET_SCIE")
    {
        out.kind = DetectorKind::Scientific;
        out.rank = 3;
    }
    else
        return false;
    out.radius = DetectorFloat(system, section, "af_radius", 30.0f);
    out.visRadius = DetectorFloat(system, section, "af_vis_radius", 3.0f);
    // CDetectList::load: af_class_1, af_class_2, ... until one is missing.
    for (int i = 1;; ++i)
    {
        char line[64];
        std::snprintf(line, sizeof(line), "af_class_%d", i);
        const std::string* artefact = system.ReadString(section, line);
        if (!artefact)
            break;
        if (!system.SectionExist(*artefact))
            continue;
        ArtefactType type;
        type.radius = out.radius;
        // af_min_freq / af_max_freq in Hz (the oldest form), else af_freq as the two periods.
        std::snprintf(line, sizeof(line), "af_min_freq_%d", i);
        if (system.LineExist(section, line))
            type.periodFar = 1.0f / std::max(DetectorFloat(system, section, line, 1.0f), 1e-3f);
        std::snprintf(line, sizeof(line), "af_max_freq_%d", i);
        if (system.LineExist(section, line))
            type.periodNear = 1.0f / std::max(DetectorFloat(system, section, line, 1.0f), 1e-3f);
        std::snprintf(line, sizeof(line), "af_freq_%d", i);
        if (const std::string* freq = system.ReadString(section, line))
        {
            type.periodNear = static_cast<float>(std::atof(GetItem(*freq, 0).c_str()));
            if (ItemCount(*freq) > 1)
                type.periodFar = static_cast<float>(std::atof(GetItem(*freq, 1).c_str()));
        }
        std::snprintf(line, sizeof(line), "af_sound_%d_", i);
        if (const std::string* sound = system.ReadString(section, line))
            type.sound = GetItem(*sound, 0);
        std::snprintf(line, sizeof(line), "af_radius_%d", i);
        type.radius = DetectorFloat(system, section, line, type.radius);
        out.types[*artefact] = type;
    }
    return true;
}

void ReadArtefactDetection(const Ini& system, const std::string& section, DetectedArtefact& out)
{
    out.section = section;
    out.rank = static_cast<int>(DetectorFloat(system, section, "af_rank", 0.0f));
    const std::string* controlled = system.ReadString(section, "can_be_controlled");
    out.canHide = controlled && Ini::IsBool(*controlled);
}

bool ArtefactVisibility::Show()
{
    sinceSeen = 0.0f;
    if (visible)
        return false;
    visible = true;
    return true;
}

bool ArtefactVisibility::Update(float dt, int rank)
{
    sinceSeen += dt;
    if (visible && rank != 0 && sinceSeen > 5.0f)
    {
        visible = false;
        return true;
    }
    return false;
}

void Detector::Reset()
{
    infos.clear();
}

Detector::Frame Detector::Update(float dt, const float detectorPosition[3], const float cameraPosition[3], const std::vector<DetectedArtefact>& around)
{
    Frame frame;
    auto distance = [&](const DetectedArtefact& a) {
        const float dx = a.position[0] - detectorPosition[0], dy = a.position[1] - detectorPosition[1], dz = a.position[2] - detectorPosition[2];
        return std::sqrt(dx * dx + dy * dy + dz * dz);
    };
    // CAfList::feel_touch_contact: within the radius, of a kind the detector knows, of its rank or below.
    const DetectedArtefact* nearest = nullptr;
    const DetectorParams::ArtefactType* nearestType = nullptr;
    float nearestDistance = std::numeric_limits<float>::max();
    std::map<std::uint16_t, Info> kept;
    for (const DetectedArtefact& a : around)
    {
        const auto type = params.types.find(a.section);
        const float d = distance(a);
        if (type == params.types.end() || a.rank > params.rank || d > params.radius)
            continue;
        if (const auto it = infos.find(a.id); it != infos.end())
            kept[a.id] = it->second;
        else
            kept[a.id] = Info();
        if (a.canHide && d < params.visRadius)
            frame.seen.push_back(a.id);
        if (d < nearestDistance)
        {
            nearestDistance = d;
            nearest = &a;
            nearestType = &type->second;
        }
        if (params.kind == DetectorKind::Elite || params.kind == DetectorKind::Scientific)
        {
            Dot dot;
            dot.id = a.id;
            dot.section = a.section;
            for (int i = 0; i < 3; ++i)
                dot.position[i] = a.position[i];
            frame.dots.push_back(std::move(dot));
        }
    }
    infos = std::move(kept);
    // The elite's Scan only fills its screen; the others sound for the nearest artefact (CAfList::scan).
    if (!nearest || params.kind == DetectorKind::Elite || params.kind == DetectorKind::Scientific)
        return frame;

    frame.hasNearest = true;
    frame.nearest = nearest->id;
    frame.signal = std::clamp(nearestType->radius > 0.0f ? nearestDistance / nearestType->radius : 0.0f, 0.0f, 1.0f);
    // CDetectList::update_sound: the period between beeps grows with the square of the distance.
    Info& info = infos[nearest->id];
    info.period = nearestType->periodNear + (nearestType->periodFar - nearestType->periodNear) * (frame.signal * frame.signal);
    if (info.soundTime > info.period)
    {
        info.soundTime = 0.0f;
        frame.beep = !nearestType->sound.empty();
        frame.beepSound = nearestType->sound;
        frame.beepFrequency = 0.9f + (1.4f - 0.9f) * (1.0f - frame.signal);
        // CSimpleDetector::Scan: its lamp flashes with the beep, for the signal's part of a second.
        if (params.kind == DetectorKind::Simple)
            frame.flashSeconds = frame.signal;
    }
    else
        info.soundTime += dt;

    if (params.kind == DetectorKind::Advanced)
    {
        // CAdvancedDetector::Scan: from the camera to the artefact.
        float dir[3] = {nearest->position[0] - cameraPosition[0], nearest->position[1] - cameraPosition[1], nearest->position[2] - cameraPosition[2]};
        const float length = std::sqrt(dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]);
        if (length > 1e-5f)
        {
            frame.hasDirection = true;
            for (int i = 0; i < 3; ++i)
                frame.direction[i] = dir[i] / length;
        }
    }
    return frame;
}
} // namespace noolith::game

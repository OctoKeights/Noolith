#pragma once

// The artefact detectors (OpenXRay xrGame: CCustomDetector with its CAfList, CSimpleDetector,
// CAdvancedDetector, CEliteDetector; CArtefact's SArtefactDetectorsSupport): what a detector in
// the hand makes of the artefacts around it. It beeps faster the nearer the nearest one lies,
// flashes (the simple one), points at it (the advanced one) or shows them all on its screen
// (the elite and scientific ones), and an artefact that hides shows itself while a detector is
// within its visibility radius. Plain C++, no Unreal: the host gives the artefacts lying about
// and plays the beeps, the lamp, the arrow and the screen's dots.

#include "NoolithData/Export.h"

#include <cstdint>
#include <map>
#include <string>
#include <vector>

namespace noolith
{
class Ini;
}

namespace noolith::game
{
enum class DetectorKind
{
    Simple,    // DET_SIMP: a beep and a lamp
    Advanced,  // DET_ADVA: an arrow towards the nearest artefact
    Elite,     // DET_ELIT: a screen with every artefact around
    Scientific // DET_SCIE: the elite's screen, and anomalies on it
};

/** A detector section's settings (CCustomDetector::Load, CDetectList::load). */
struct DetectorParams
{
    struct ArtefactType
    {
        float periodNear = 0.05f; // seconds between beeps right at the artefact (af_freq_N's first)
        float periodFar = 2.0f;   // ... and at the edge of its radius
        float radius = 30.0f;     // af_radius_N, else the detector's af_radius
        std::string sound;        // af_sound_N_
    };
    DetectorKind kind = DetectorKind::Simple;
    int rank = 1;             // the artefacts it finds: those of its rank and below (af_rank)
    float radius = 30.0f;     // af_radius: how far it feels artefacts
    float visRadius = 3.0f;   // af_vis_radius: hidden artefacts this near show themselves
    std::map<std::string, ArtefactType> types; // by artefact section

    /** False if the section isn't a detector (its class). */
    NOOLITH_DATA_API static bool Load(const Ini& system, const std::string& section, DetectorParams& out);
};

/** An artefact lying on the level, as the detector needs it. */
struct DetectedArtefact
{
    std::uint16_t id = 0;
    std::string section;
    float position[3] = {0.0f, 0.0f, 0.0f};
    int rank = 0;             // af_rank
    bool canHide = false;     // can_be_controlled: unseen until a detector comes near
};

/** af_rank and can_be_controlled of an artefact's section. */
NOOLITH_DATA_API void ReadArtefactDetection(const Ini& system, const std::string& section, DetectedArtefact& out);

/**
 * SArtefactDetectorsSupport's visibility of one hiding artefact: shown by a detector nearby, it
 * hides again five seconds after the last time one saw it.
 */
struct ArtefactVisibility
{
    bool visible = false;
    float sinceSeen = 0.0f;
    /** A detector within reach this frame. True if the artefact has just shown itself. */
    NOOLITH_DATA_API bool Show();
    /** A frame passing. True if it has just hidden again (a ranked artefact, five seconds unseen). */
    NOOLITH_DATA_API bool Update(float dt, int rank);
};

class Detector
{
public:
    struct Dot
    {
        std::uint16_t id = 0;
        std::string section;
        float position[3] = {0.0f, 0.0f, 0.0f};
    };
    /** What a frame of the working detector gives the host. */
    struct Frame
    {
        std::vector<std::uint16_t> seen; // hiding artefacts within the visibility radius (CArtefact::SwitchVisibility(true))
        bool hasNearest = false;
        std::uint16_t nearest = 0;
        float signal = 0.0f;       // distance to the nearest over its radius, 0 (on it) .. 1
        bool beep = false;         // play beepSound now, at beepFrequency
        std::string beepSound;
        float beepFrequency = 1.0f;
        float flashSeconds = 0.0f; // the simple detector's lamp lights for this long (with a beep)
        bool hasDirection = false; // the advanced detector's arrow, from the camera to the nearest
        float direction[3] = {0.0f, 0.0f, 0.0f};
        std::vector<Dot> dots;     // the elite and scientific detectors' screens
    };

    DetectorParams params;

    /**
     * CCustomDetector::UpfateWork with Scan: the artefacts within the detector's radius that it
     * can find (not carried: the host leaves those out), by the detector's and the camera's places.
     */
    NOOLITH_DATA_API Frame Update(float dt, const float detectorPosition[3], const float cameraPosition[3], const std::vector<DetectedArtefact>& around);
    /** The detector put away: the beeps' clocks start over. */
    NOOLITH_DATA_API void Reset();

private:
    struct Info
    {
        float soundTime = 0.0f, period = 0.0f;
    };
    std::map<std::uint16_t, Info> infos;
};
} // namespace noolith::game

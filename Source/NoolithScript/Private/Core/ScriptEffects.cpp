// The scripts' world sounds and particle effects (OpenXRay xrGame: script_sound.cpp, CScriptSound;
// script_particles.cpp, CScriptParticles): sound_object and particles_object keep what the scripts
// set and have the host play it, answering for it by the host's handle. As in X-Ray, a script
// object that goes takes its sound or effect with it.

#include "Compiler.h"

#include "GameObject.h"
#include "LuaInclude.h"
#include "ScriptCore.h"
#include "ScriptMath.h"

namespace noolith::script
{
namespace
{
// ref_sound's play flags (sound_object.looped, s2d, s3d).
constexpr int kSoundLooped = 1;
constexpr int kSound2D = 2;

class SoundObject
{
public:
    SoundObject(lua_State* L, const char* name) : SoundObject(L, name, 0) {}
    // The second argument is the sound's type (ESoundTypes: st_Effect, ...), which only sorts it
    // for the AI's hearing in X-Ray.
    SoundObject(lua_State* L, const char* name, int type) : engine(Engine::Get(L))
    {
        (void)type;
        play.name = name ? name : "";
    }
    // ~CScriptSound: the sound stops with its script object.
    ~SoundObject() { Stop(); }
    SoundObject(const SoundObject&) = delete;
    SoundObject& operator=(const SoundObject&) = delete;

    // play(object[, delay[, flags]]): where the object is, unless 2D.
    void Play(GameObject* object) { Start(object, nullptr, 0.0f, 0); }
    void PlayDelay(GameObject* object, float delay) { Start(object, nullptr, delay, 0); }
    void PlayFlags(GameObject* object, float delay, int flags) { Start(object, nullptr, delay, flags); }
    void PlayAtPos(GameObject* object, const Fvector& position) { Start(object, &position, 0.0f, 0); }
    void PlayAtPosDelay(GameObject* object, const Fvector& position, float delay) { Start(object, &position, delay, 0); }
    void PlayAtPosFlags(GameObject* object, const Fvector& position, float delay, int flags) { Start(object, &position, delay, flags); }

    // play_no_feedback(object, flags, delay, position, volume): a copy that plays on by itself.
    void PlayNoFeedback(GameObject* object, int flags, float delay, const Fvector& position, float volume)
    {
        (void)object;
        if (!engine)
            return;
        SoundPlay once = play;
        once.looped = false;
        once.delay = delay;
        once.volume = volume;
        once.positioned = (flags & kSound2D) == 0;
        Place(once, position);
        engine->GetHost().StartSound(once);
    }

    void Stop() { End(false); }
    void StopDeferred() { End(true); }
    bool Playing() const { return handle != 0 && engine && engine->GetHost().SoundPlaying(handle); }

    // length(): milliseconds, the tails' included.
    uint32_t Length() const
    {
        if (!engine)
            return 0;
        uint32_t total = engine->GetHost().SoundLength(play.name);
        for (const std::string& tail : play.tails)
            total += engine->GetHost().SoundLength(tail);
        return total;
    }
    void AttachTail(const char* name)
    {
        if (name && *name)
            play.tails.emplace_back(name);
    }

    Fvector GetPosition() const { return Fvector().set(play.position[0], play.position[1], play.position[2]); }
    void SetPosition(const Fvector& position)
    {
        Place(play, position);
        Changed();
    }
    float GetVolume() const { return play.volume; }
    void SetVolume(float value)
    {
        play.volume = value;
        Changed();
    }
    float GetFrequency() const { return play.frequency; }
    void SetFrequency(float value)
    {
        play.frequency = value;
        Changed();
    }
    float GetMinDistance() const { return play.minDistance; }
    void SetMinDistance(float value)
    {
        play.minDistance = value;
        Changed();
    }
    float GetMaxDistance() const { return play.maxDistance; }
    void SetMaxDistance(float value)
    {
        play.maxDistance = value;
        Changed();
    }

private:
    static void Place(SoundPlay& to, const Fvector& position)
    {
        to.position[0] = position.x;
        to.position[1] = position.y;
        to.position[2] = position.z;
    }

    void Start(GameObject* object, const Fvector* position, float delay, int flags)
    {
        if (!engine)
            return;
        // ref_sound::play starts it over.
        End(false);
        play.looped = (flags & kSoundLooped) != 0;
        play.positioned = (flags & kSound2D) == 0;
        play.delay = delay;
        if (position)
            Place(play, *position);
        else if (object && play.positioned)
            Place(play, object->position());
        handle = engine->GetHost().StartSound(play);
    }

    void End(bool deferred)
    {
        if (handle != 0 && engine)
            engine->GetHost().StopSound(handle, deferred);
        handle = 0;
    }

    void Changed()
    {
        if (handle != 0 && engine)
            engine->GetHost().UpdateSound(handle, play);
    }

    Engine* engine = nullptr;
    SoundPlay play;
    uint32_t handle = 0;
};

class ParticlesObject
{
public:
    ParticlesObject(lua_State* L, const char* name) : engine(Engine::Get(L)), effect(name ? name : "") {}
    // ~CScriptParticles: the effect goes with its script object.
    ~ParticlesObject()
    {
        if (handle != 0 && engine)
            engine->GetHost().RemoveParticles(handle);
    }
    ParticlesObject(const ParticlesObject&) = delete;
    ParticlesObject& operator=(const ParticlesObject&) = delete;

    // play(): where it was put last (move_to, play_at_pos); play_at_pos: there.
    void Play() { Start(); }
    void PlayAtPos(const Fvector& at)
    {
        position = at;
        Start();
    }
    // move_to(position, velocity): the effect follows (its velocity comes from the move).
    void MoveTo(const Fvector& at, const Fvector& velocity)
    {
        (void)velocity;
        position = at;
        if (handle != 0 && engine)
        {
            const float p[3] = {position.x, position.y, position.z};
            engine->GetHost().MoveParticles(handle, p);
        }
    }
    void Stop() { End(false); }
    void StopDeferred() { End(true); }
    bool Playing() const { return handle != 0 && engine && engine->GetHost().ParticlesPlaying(handle); }
    bool Looped() const { return engine && engine->GetHost().ParticlesLooped(effect); }

    // The effect along an animation path (anims\*.anm, CScriptParticlesCustom's motion): not
    // ported yet, so it stays where it's put.
    void LoadPath(const char*) {}
    void StartPath(bool) {}
    void StopPath() {}
    void PausePath(bool) {}

private:
    void Start()
    {
        if (!engine)
            return;
        // CParticlesObject::Play starts it over; what's out already lives on.
        End(true);
        const float p[3] = {position.x, position.y, position.z};
        handle = engine->GetHost().StartParticles(effect, p);
    }

    void End(bool deferred)
    {
        if (handle != 0 && engine)
            engine->GetHost().StopParticles(handle, deferred);
        handle = 0;
    }

    Engine* engine = nullptr;
    std::string effect;
    Fvector position;
    uint32_t handle = 0;
};
} // namespace

void ExportEffects(Engine& engine)
{
    using namespace luabind;
    module(engine.State())
    [
        class_<SoundObject>("sound_object")
            .enum_("sound_play_type")
            [
                value("looped", kSoundLooped),
                value("s2d", kSound2D),
                value("s3d", 0)
            ]
            .def(constructor<lua_State*, const char*>())
            .def(constructor<lua_State*, const char*, int>())
            .property("volume", &SoundObject::GetVolume, &SoundObject::SetVolume)
            .property("frequency", &SoundObject::GetFrequency, &SoundObject::SetFrequency)
            .property("min_distance", &SoundObject::GetMinDistance, &SoundObject::SetMinDistance)
            .property("max_distance", &SoundObject::GetMaxDistance, &SoundObject::SetMaxDistance)
            .def("play", &SoundObject::Play)
            .def("play", &SoundObject::PlayDelay)
            .def("play", &SoundObject::PlayFlags)
            .def("play_at_pos", &SoundObject::PlayAtPos)
            .def("play_at_pos", &SoundObject::PlayAtPosDelay)
            .def("play_at_pos", &SoundObject::PlayAtPosFlags)
            .def("play_no_feedback", &SoundObject::PlayNoFeedback)
            .def("stop", &SoundObject::Stop)
            .def("stop_deffered", &SoundObject::StopDeferred)
            .def("playing", &SoundObject::Playing)
            .def("length", &SoundObject::Length)
            .def("attach_tail", &SoundObject::AttachTail)
            .def("get_position", &SoundObject::GetPosition)
            .def("set_position", &SoundObject::SetPosition),

        class_<ParticlesObject>("particles_object")
            .def(constructor<lua_State*, const char*>())
            .def("play", &ParticlesObject::Play)
            .def("play_at_pos", &ParticlesObject::PlayAtPos)
            .def("move_to", &ParticlesObject::MoveTo)
            .def("stop", &ParticlesObject::Stop)
            .def("stop_deffered", &ParticlesObject::StopDeferred)
            .def("playing", &ParticlesObject::Playing)
            .def("looped", &ParticlesObject::Looped)
            .def("load_path", &ParticlesObject::LoadPath)
            .def("start_path", &ParticlesObject::StartPath)
            .def("stop_path", &ParticlesObject::StopPath)
            .def("pause_path", &ParticlesObject::PausePath)
    ];
}
} // namespace noolith::script

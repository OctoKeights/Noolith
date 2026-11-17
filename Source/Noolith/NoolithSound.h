#pragma once

#include "CoreMinimal.h"
#include "NoolithEnvironment.h"
#include "Subsystems/WorldSubsystem.h"

#include "noolith.h"

#include <memory>

#include "NoolithSound.generated.h"

class UAudioComponent;
class UReverbEffect;
class USoundAttenuation;
class USoundWaveProcedural;


/** Kinds of footstep, as the X-Ray actor makes them. */
enum class ENoolithStep : uint8
{
	Walk,
	Run,    // X-Ray plays the material pair's "breaking" sounds for running, when it has them
	Crouch,
	Land,   // after a jump or fall
};

/** A decoded game sound (16-bit PCM) with X-Ray's 3D parameters from the .ogg file. */
struct FNoolithSoundData
{
	TArray<int16> Samples; // interleaved
	int32 Channels = 0;
	int32 SampleRate = 0;
	float MinDistance = 1.0f;   // metres
	float MaxDistance = 300.0f; // metres
	float BaseVolume = 1.0f;

	float Seconds() const { return Channels && SampleRate ? float(Samples.Num()) / Channels / SampleRate : 0.0f; }
};

/**
 * Game sounds through Unreal's audio engine.
 *
 * The converter copies the games' .ogg files unchanged (sounds/...); they're decoded here when first
 * used (the core's port of stb_vorbis, rustb-vorbis) and played as procedural sound waves, 3D with an attenuation
 * built from the distance range X-Ray stores in each file.
 *
 * Also plays, like X-Ray:
 *  - the level's static sounds (level.snd_static: position, volume, pitch, active hours, play and
 *    pause times; CLevelSoundManager), loaded with the level;
 *  - the weather's ambient sound channels (random sounds around the listener, CEnvAmbient), which
 *    change with the hour's "ambient" set.
 *  - footsteps: the sounds of the material pair (creatures\\actor, the surface's game material)
 *    from gamemtl.xr, the surface found by UNoolithSurfaceSubsystem;
 *  - reverb: the listener's sound environment (senvironment.xr EAX presets) as an Unreal reverb
 *    effect, chosen like X-Ray from level.snd_env where the level has one, else from the space
 *    around the listener (traces: a small room, a house, a hall, a corridor, a yard, open ground).
 * Console: noolith.SoundVolume, noolith.AmbientVolume, noolith.FootstepVolume, noolith.Reverb,
 * noolith.PlaySound <path>, noolith.SoundEnv (shows the current environment).
 */
UCLASS()
class NOOLITH_API UNoolithSoundSubsystem : public UTickableWorldSubsystem
{
	GENERATED_BODY()

public:
	static UNoolithSoundSubsystem* Get(const UWorld* World);

	virtual void Tick(float DeltaTime) override;
	virtual TStatId GetStatId() const override;
	virtual bool DoesSupportWorldType(const EWorldType::Type WorldType) const override;
	virtual void Deinitialize() override;

	/**
	 * Plays a game sound ("ambient\\night\\..." or "sounds/ambient/..."): at Location if given, else 2D.
	 * bUi: a menu sound, which keeps playing while the game is paused.
	 */
	UAudioComponent* Play(const FString& GamePath, const FVector* Location, float Volume = 1.0f, float Pitch = 1.0f,
		bool bLoop = false, bool bAmbient = false, bool bUi = false);

	/** A playing 3D sound's distance range (metres): full volume within MinDistance, silent past MaxDistance. */
	void SetDistances(UAudioComponent* Component, float MinDistance, float MaxDistance);

	/** The level's static sounds: from <LevelDir>/level.snd_static. */
	void LoadLevelSounds(const FString& LevelDir);
	void ClearLevelSounds();

	/** Decoded sound, cached; nullptr if it can't be read. */
	TSharedPtr<const FNoolithSoundData> LoadSound(const FString& GamePath);

	/**
	 * Plays a footstep for a foot at Foot (cm) on whatever surface is under it. Returns the surface's
	 * game material name ("materials\\earth"), empty if there's no level surface below.
	 */
	FString PlayFootstep(const FVector& Foot, ENoolithStep Kind, float Volume = 1.0f);

	/** Name of the sound environment applied now ("room", "yard", ...; empty = none). */
	FString GetCurrentEnvironment() const { return CurrentEnvName; }

private:
	struct FStaticSound
	{
		FString Sound;
		FVector Position;
		float Volume = 1.0f;
		float Pitch = 1.0f;
		FIntPoint ActiveTime; // ms of the game day, 0,0 = always
		FIntPoint PlayTime;   // ms
		FIntPoint PauseTime;  // ms; 0,0 = loop forever
		double NextTime = 0.0;
		double StopTime = 0.0;
		TWeakObjectPtr<UAudioComponent> Playing;
	};

	struct FAmbientState
	{
		double NextTime = 0.0;
	};

	USoundAttenuation* GetAttenuation(float MinDistance, float MaxDistance);
	void UpdateStaticSounds(double Now, float GameTimeMs);
	void UpdateAmbient(double Now);
	void UpdateReverb(double Now);
	void LoadEnvironments();
	/** Environment by looking at the space around the listener (no level.snd_env). */
	FString GuessEnvironment(const FVector& Listener) const;
	UReverbEffect* GetReverb(int32 Preset);

	UPROPERTY(Transient)
	TMap<int32, TObjectPtr<UReverbEffect>> ReverbEffects;

	std::unique_ptr<NoolithSoundEnvironments, decltype(&noolith_sound_environments_free)> Environments{nullptr, &noolith_sound_environments_free};
	std::unique_ptr<NoolithSoundEnvironmentGeometry, decltype(&noolith_sound_environment_geometry_free)> EnvironmentGeometry{
		nullptr, &noolith_sound_environment_geometry_free};
	FString EnvironmentsFile;
	FString CurrentEnvName;
	int32 CurrentEnv = INDEX_NONE;
	double NextReverbTime = 0.0;
	float AppliedReverbStrength = -1.0f;
	FVector LastReverbListener = FVector(1e30);

	int32 LastStepSound = INDEX_NONE;
	int32 LastStepMaterial = INDEX_NONE;
	int32 LastPickedMaterial = INDEX_NONE; // underfoot, kept while nothing is found
	FString LastPickedName;

	UPROPERTY(Transient)
	TMap<FString, TObjectPtr<USoundAttenuation>> Attenuations;

	TArray<FStaticSound> StaticSounds;
	FString AmbientName;
	TArray<FNoolithAmbientChannel> AmbientChannels;
	TArray<FAmbientState> AmbientStates;
	TSet<FString> Missing;
};

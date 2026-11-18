#include "NoolithSound.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithEnvironment.h"
#include "NoolithSurfaces.h"

#include "NoolithText.h"

#include "Camera/PlayerCameraManager.h"
#include "Components/AudioComponent.h"
#include "Engine/World.h"
#include "GameFramework/PlayerController.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "Kismet/GameplayStatics.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Sound/ReverbEffect.h"
#include "Sound/SoundAttenuation.h"
#include "Sound/SoundWaveProcedural.h"

#include <memory>

static TAutoConsoleVariable<float> CVarNoolithSoundVolume(
	TEXT("noolith.SoundVolume"), 1.0f, TEXT("Volume of the game's sounds (0..1)."));

static TAutoConsoleVariable<float> CVarNoolithFootstepVolume(
	TEXT("noolith.FootstepVolume"), 1.0f, TEXT("Volume of the player's footsteps, on top of noolith.SoundVolume."));

static TAutoConsoleVariable<float> CVarNoolithReverb(
	TEXT("noolith.Reverb"), 1.0f,
	TEXT("Strength of the reverb from the games' sound environments (0 = off, 1 = as the game, up to 2)."));

static TAutoConsoleVariable<FString> CVarNoolithReverbOutdoor(
	TEXT("noolith.ReverbOutdoor"), TEXT(""),
	TEXT("Sound environment for open ground on levels without level.snd_env (empty = none, as X-Ray; e.g. open_space or forest)."));

static TAutoConsoleVariable<float> CVarNoolithAmbientVolume(
	TEXT("noolith.AmbientVolume"), 1.0f, TEXT("Volume of ambient sounds (weather ambience and the level's static sounds), on top of noolith.SoundVolume."));

namespace
{
	// Decoded sounds are shared by every world (PIE, levels): keyed by full file path. Kept within a
	// budget: past it, the longest unused sounds that nothing is playing are let go.
	struct FCachedSound
	{
		TSharedPtr<const FNoolithSoundData> Data;
		uint64 LastUse = 0;
	};
	TMap<FString, FCachedSound> GSoundCache;
	int64 GSoundCacheBytes = 0;
	uint64 GSoundCacheClock = 0;
	constexpr int64 SoundCacheBudget = 256ll * 1024 * 1024;

	int64 SoundBytes(const FNoolithSoundData& Data)
	{
		return static_cast<int64>(Data.Samples.Num()) * static_cast<int64>(sizeof(int16));
	}

	void TrimSoundCache()
	{
		if (GSoundCacheBytes <= SoundCacheBudget)
		{
			return;
		}
		TArray<TPair<uint64, FString>> Idle; // (only the cache holds them: not playing, not held by anyone)
		for (const TPair<FString, FCachedSound>& Pair : GSoundCache)
		{
			if (Pair.Value.Data.GetSharedReferenceCount() == 1)
			{
				Idle.Emplace(Pair.Value.LastUse, Pair.Key);
			}
		}
		Idle.Sort([](const TPair<uint64, FString>& A, const TPair<uint64, FString>& B) { return A.Key < B.Key; });
		for (const TPair<uint64, FString>& Entry : Idle)
		{
			if (GSoundCacheBytes <= SoundCacheBudget)
			{
				break;
			}
			if (const FCachedSound* Cached = GSoundCache.Find(Entry.Value))
			{
				GSoundCacheBytes -= SoundBytes(*Cached->Data);
				GSoundCache.Remove(Entry.Value);
			}
		}
	}

	/** "ambient\\night\\owl" or "sounds/ambient/night/owl.ogg" -> "sounds/ambient/night/owl.ogg" */
	FString SoundFile(FString Path)
	{
		Path = Path.TrimStartAndEnd().ToLower();
		Path.ReplaceInline(TEXT("\\"), TEXT("/"));
		if (Path.EndsWith(TEXT(".ogg")) || Path.EndsWith(TEXT(".wav")))
		{
			Path.LeftChopInline(4);
		}
		if (!Path.StartsWith(TEXT("sounds/")))
		{
			Path = TEXT("sounds/") + Path;
		}
		return Path + TEXT(".ogg");
	}

	FVector XrayPosition(const float P[3])
	{
		return FVector(P[2], P[0], P[1]) * 100.0f; // X-Ray (x right, y up, z forward, m) -> Unreal (cm)
	}

	double RandomRange(int32 Low, int32 High)
	{
		return (Low >= High ? Low : FMath::RandRange(Low, High)) / 1000.0;
	}
}

UNoolithSoundSubsystem* UNoolithSoundSubsystem::Get(const UWorld* World)
{
	return World ? World->GetSubsystem<UNoolithSoundSubsystem>() : nullptr;
}

bool UNoolithSoundSubsystem::DoesSupportWorldType(const EWorldType::Type WorldType) const
{
	return WorldType == EWorldType::Game || WorldType == EWorldType::PIE;
}

TStatId UNoolithSoundSubsystem::GetStatId() const
{
	RETURN_QUICK_DECLARE_CYCLE_STAT(UNoolithSoundSubsystem, STATGROUP_Tickables);
}

void UNoolithSoundSubsystem::Deinitialize()
{
	ClearLevelSounds();
	Super::Deinitialize();
}

TSharedPtr<const FNoolithSoundData> UNoolithSoundSubsystem::LoadSound(const FString& GamePath)
{
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(GetWorld());
	if (!Assets)
	{
		return nullptr;
	}
	const FString File = FPaths::Combine(Assets->GetGameDataDir(), SoundFile(GamePath));
	if (FCachedSound* Cached = GSoundCache.Find(File))
	{
		Cached->LastUse = ++GSoundCacheClock;
		return Cached->Data;
	}
	if (Missing.Contains(File))
	{
		return nullptr;
	}

	TArray<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *File))
	{
		Missing.Add(File);
		UE_LOG(LogNoolith, Verbose, TEXT("Noolith: sound %s: not found"), *File);
		return nullptr;
	}
	const std::unique_ptr<NoolithDecodedSound, decltype(&noolith_sound_free)> Decoded(
		noolith_sound_decode(NoolithStr{reinterpret_cast<const char*>(Bytes.GetData()), static_cast<size_t>(Bytes.Num())}), &noolith_sound_free);
	NoolithSoundInfo Info = {};
	size_t SampleCount = 0;
	const int16_t* Samples = Decoded ? noolith_sound_samples(Decoded.get(), &SampleCount) : nullptr;
	if (!Decoded || !noolith_sound_info(Decoded.get(), &Info) || (!Samples && SampleCount > 0))
	{
		Missing.Add(File);
		UE_LOG(LogNoolith, Verbose, TEXT("Noolith: sound %s: %s"), *File, *NoolithToString(noolith_last_error()));
		return nullptr;
	}
	TSharedPtr<FNoolithSoundData> Data = MakeShared<FNoolithSoundData>();
	Data->Samples.Append(Samples, static_cast<int32>(SampleCount));
	Data->Channels = Info.channels;
	Data->SampleRate = Info.sample_rate;
	Data->MinDistance = Info.params.min_distance;
	Data->MaxDistance = Info.params.max_distance;
	Data->BaseVolume = Info.params.base_volume;
	TrimSoundCache();
	GSoundCache.Add(File, FCachedSound{Data, ++GSoundCacheClock});
	GSoundCacheBytes += SoundBytes(*Data);
	return Data;
}

USoundAttenuation* UNoolithSoundSubsystem::GetAttenuation(float MinDistance, float MaxDistance)
{
	const FString Key = FString::Printf(TEXT("%.1f|%.1f"), MinDistance, MaxDistance);
	if (const TObjectPtr<USoundAttenuation>* Found = Attenuations.Find(Key))
	{
		return *Found;
	}
	// X-Ray (OpenAL): full volume within the minimum distance, fading out to the maximum.
	USoundAttenuation* Attenuation = NewObject<USoundAttenuation>(this);
	FSoundAttenuationSettings& A = Attenuation->Attenuation;
	A.bAttenuate = true;
	A.bSpatialize = true;
	A.AttenuationShape = EAttenuationShape::Sphere;
	A.AttenuationShapeExtents = FVector(MinDistance * 100.0f, 0.0f, 0.0f);
	A.FalloffDistance = FMath::Max((MaxDistance - MinDistance) * 100.0f, 100.0f);
	A.DistanceAlgorithm = EAttenuationDistanceModel::NaturalSound;
	Attenuations.Add(Key, Attenuation);
	return Attenuation;
}

void UNoolithSoundSubsystem::SetDistances(UAudioComponent* Component, float MinDistance, float MaxDistance)
{
	if (Component && MaxDistance > 0.0f)
	{
		if (const USoundAttenuation* Attenuation = GetAttenuation(MinDistance, FMath::Max(MaxDistance, MinDistance)))
		{
			Component->AdjustAttenuation(Attenuation->Attenuation);
		}
	}
}

UAudioComponent* UNoolithSoundSubsystem::Play(const FString& GamePath, const FVector* Location, float Volume, float Pitch, bool bLoop, bool bAmbient, bool bUi)
{
	UWorld* World = GetWorld();
	TSharedPtr<const FNoolithSoundData> Data = LoadSound(GamePath);
	if (!World || !Data.IsValid() || Data->Samples.Num() == 0)
	{
		return nullptr;
	}

	USoundWaveProcedural* Wave = NewObject<USoundWaveProcedural>(this);
	Wave->SetSampleRate(Data->SampleRate);
	Wave->NumChannels = Data->Channels;
	Wave->Duration = bLoop ? INDEFINITELY_LOOPING_DURATION : Data->Seconds();
	Wave->SoundGroup = SOUNDGROUP_Default;
	Wave->bLooping = false;

	// Fed from the shared samples a quarter second at a time as it plays (on the audio thread, when
	// the wave runs short), instead of a copy of the whole sound per play. A loop starts over at the
	// end, as procedural waves don't loop by themselves. The samples never change once decoded.
	struct FCursor
	{
		int64 Next = 0;
	};
	const TSharedRef<FCursor, ESPMode::ThreadSafe> Cursor = MakeShared<FCursor, ESPMode::ThreadSafe>();
	const int64 Channels = FMath::Max(1, Data->Channels);
	const int64 Chunk = FMath::Max<int64>(static_cast<int64>(Data->SampleRate) * Channels / 4, 1024) / Channels * Channels;
	auto Feed = [Data, Cursor, bLoop, Chunk](USoundWaveProcedural* InWave, int64 Wanted)
	{
		const int64 Total = Data->Samples.Num();
		int64 Left = FMath::Max(Wanted, Chunk);
		while (Left > 0)
		{
			if (Cursor->Next >= Total)
			{
				if (!bLoop)
				{
					return;
				}
				Cursor->Next = 0;
			}
			const int64 Count = FMath::Min(Left, Total - Cursor->Next);
			InWave->QueueAudio(reinterpret_cast<const uint8*>(Data->Samples.GetData() + Cursor->Next), static_cast<int32>(Count * static_cast<int64>(sizeof(int16))));
			Cursor->Next += Count;
			Left -= Count;
		}
	};
	Feed(Wave, Chunk * 2);
	Wave->OnSoundWaveProceduralUnderflow.BindLambda([Feed](USoundWaveProcedural* InWave, int32 SamplesRequired)
	{
		Feed(InWave, SamplesRequired);
	});

	const float FinalVolume = Volume * Data->BaseVolume * CVarNoolithSoundVolume.GetValueOnGameThread() *
		(bAmbient ? CVarNoolithAmbientVolume.GetValueOnGameThread() : 1.0f);
	if (Location)
	{
		return UGameplayStatics::SpawnSoundAtLocation(World, Wave, *Location, FRotator::ZeroRotator, FinalVolume, Pitch, 0.0f,
			GetAttenuation(Data->MinDistance, Data->MaxDistance), nullptr, true);
	}
	UAudioComponent* Component = UGameplayStatics::CreateSound2D(World, Wave, FinalVolume, Pitch, 0.0f, nullptr, false, true);
	if (Component)
	{
		Component->bIsUISound = bUi; // set before Play: it's read when the sound starts
		Component->Play();
	}
	return Component;
}

void UNoolithSoundSubsystem::LoadLevelSounds(const FString& LevelDir)
{
	ClearLevelSounds();

	// Sound environments: the presets (senvironment.xr) and, if the level has it, the geometry
	// that says which applies where (level.snd_env).
	LoadEnvironments();
	EnvironmentGeometry.reset();
	TArray<uint8> EnvBytes;
	const FString EnvFile = FPaths::Combine(LevelDir, TEXT("level.snd_env"));
	if (Environments && IFileManager::Get().FileExists(*EnvFile) && FFileHelper::LoadFileToArray(EnvBytes, *EnvFile))
	{
		EnvironmentGeometry.reset(noolith_sound_environment_geometry_load(
			NoolithStr{reinterpret_cast<const char*>(EnvBytes.GetData()), static_cast<size_t>(EnvBytes.Num())}, Environments.get()));
		if (EnvironmentGeometry)
		{
			UE_LOG(LogNoolith, Log, TEXT("Noolith: level.snd_env, %d triangles"),
				static_cast<int32>(noolith_sound_environment_geometry_triangle_count(EnvironmentGeometry.get())));
		}
		else
		{
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: level.snd_env: %s"), *NoolithToString(noolith_last_error()));
		}
	}
	CurrentEnv = INDEX_NONE;
	CurrentEnvName.Reset();
	LastReverbListener = FVector(1e30);

	// level.snd_static: one chunk per sound, each holding chunk 0 with
	// stringZ name, vec3 position, float volume, float frequency, u32 active/play/pause times (x, y).
	TArray<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *FPaths::Combine(LevelDir, TEXT("level.snd_static"))))
	{
		return;
	}
	int64 Pos = 0;
	while (Pos + 8 <= Bytes.Num())
	{
		uint32 Id, Size;
		FMemory::Memcpy(&Id, &Bytes[Pos], 4);
		FMemory::Memcpy(&Size, &Bytes[Pos + 4], 4);
		const int64 Start = Pos + 8;
		Pos = Start + Size;
		if (Pos > Bytes.Num() || (Id & 0x80000000u) || Size < 8)
		{
			continue; // truncated or compressed
		}
		// Sub-chunk 0
		uint32 SubId, SubSize;
		FMemory::Memcpy(&SubId, &Bytes[Start], 4);
		FMemory::Memcpy(&SubSize, &Bytes[Start + 4], 4);
		int64 At = Start + 8;
		const int64 End = FMath::Min<int64>(At + SubSize, Pos);
		if (SubId != 0)
		{
			continue;
		}
		FString Name;
		while (At < End && Bytes[At] != 0)
		{
			Name.AppendChar(static_cast<TCHAR>(Bytes[At++]));
		}
		++At;
		if (At + 12 + 8 + 24 > End)
		{
			continue;
		}
		float P[3], Volume, Freq;
		uint32 T[6];
		FMemory::Memcpy(P, &Bytes[At], 12);
		FMemory::Memcpy(&Volume, &Bytes[At + 12], 4);
		FMemory::Memcpy(&Freq, &Bytes[At + 16], 4);
		FMemory::Memcpy(T, &Bytes[At + 20], 24);

		FStaticSound& Sound = StaticSounds.AddDefaulted_GetRef();
		Sound.Sound = Name;
		Sound.Position = XrayPosition(P);
		Sound.Volume = Volume;
		Sound.Pitch = Freq > 0.0f ? Freq : 1.0f;
		Sound.ActiveTime = FIntPoint(int32(T[0]), int32(T[1]));
		Sound.PlayTime = FIntPoint(int32(T[2]), int32(T[3]));
		Sound.PauseTime = FIntPoint(int32(T[4]), int32(T[5]));
	}
	UE_LOG(LogNoolith, Log, TEXT("Noolith: %d static level sounds"), StaticSounds.Num());
}

void UNoolithSoundSubsystem::ClearLevelSounds()
{
	for (FStaticSound& Sound : StaticSounds)
	{
		if (Sound.Playing.IsValid())
		{
			Sound.Playing->Stop();
		}
	}
	StaticSounds.Reset();
}

void UNoolithSoundSubsystem::UpdateStaticSounds(double Now, float GameTimeMs)
{
	// CLevelSoundManager / SStaticSound::Update
	for (FStaticSound& S : StaticSounds)
	{
		const bool bPlaying = S.Playing.IsValid() && S.Playing->IsPlaying();
		const bool bActive = (S.ActiveTime.X == 0 && S.ActiveTime.Y == 0) || (GameTimeMs >= S.ActiveTime.X && GameTimeMs < S.ActiveTime.Y);
		if (!bActive)
		{
			if (bPlaying)
			{
				S.Playing->Stop();
			}
			continue;
		}
		if (bPlaying)
		{
			if (Now >= S.StopTime)
			{
				S.Playing->Stop();
			}
			continue;
		}
		if (S.PauseTime.X == 0 && S.PauseTime.Y == 0)
		{
			// Looped for good: started again if it stops (culled, or its voice taken by a louder
			// sound), but no more than once a second.
			if (Now < S.NextTime)
			{
				continue;
			}
			S.Playing = Play(S.Sound, &S.Position, S.Volume, S.Pitch, true, true);
			S.StopTime = TNumericLimits<double>::Max();
			S.NextTime = Now + 1.0;
			if (!S.Playing.IsValid())
			{
				S.NextTime = S.StopTime = Now + 1.0e9; // missing sound: don't retry every frame
			}
			continue;
		}
		if (Now < S.NextTime)
		{
			continue;
		}
		const bool bFullPlay = S.PlayTime.X == 0 && S.PlayTime.Y == 0;
		S.Playing = Play(S.Sound, &S.Position, S.Volume, S.Pitch, !bFullPlay, true);
		if (bFullPlay)
		{
			TSharedPtr<const FNoolithSoundData> Data = LoadSound(S.Sound);
			S.StopTime = TNumericLimits<double>::Max();
			S.NextTime = Now + (Data.IsValid() ? Data->Seconds() : 1.0) + RandomRange(S.PauseTime.X, S.PauseTime.Y);
		}
		else
		{
			S.StopTime = Now + RandomRange(S.PlayTime.X, S.PlayTime.Y);
			S.NextTime = S.StopTime + RandomRange(S.PauseTime.X, S.PauseTime.Y);
		}
	}
}

void UNoolithSoundSubsystem::UpdateAmbient(double Now)
{
	// CEnvAmbient: each channel plays a random one of its sounds at a random spot around the
	// listener, then waits a random period.
	UWorld* World = GetWorld();
	const UNoolithEnvironmentSubsystem* Environment = UNoolithEnvironmentSubsystem::Get(World);
	if (!Environment)
	{
		return;
	}
	const FString Ambient = Environment->GetCurrentAmbient();
	if (Ambient != AmbientName)
	{
		AmbientName = Ambient;
		AmbientChannels = Environment->GetAmbientChannels(Ambient);
		AmbientStates.SetNum(AmbientChannels.Num());
		for (int32 i = 0; i < AmbientChannels.Num(); ++i)
		{
			const FIntVector4& P = AmbientChannels[i].Period;
			AmbientStates[i].NextTime = Now + RandomRange(P.X, P.Y);
		}
		UE_LOG(LogNoolith, Verbose, TEXT("Noolith: ambient %s, %d sound channels"), *Ambient, AmbientChannels.Num());
	}
	const APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
	if (!PC || !PC->PlayerCameraManager || AmbientChannels.Num() == 0)
	{
		return;
	}
	const FVector Listener = PC->PlayerCameraManager->GetCameraLocation();
	for (int32 i = 0; i < AmbientChannels.Num(); ++i)
	{
		const FNoolithAmbientChannel& Channel = AmbientChannels[i];
		FAmbientState& State = AmbientStates[i];
		if (Now < State.NextTime || Channel.Sounds.Num() == 0)
		{
			continue;
		}
		const float Angle = FMath::FRandRange(0.0f, 2.0f * UE_PI);
		const float Distance = FMath::FRandRange(static_cast<float>(Channel.Distance.X), static_cast<float>(Channel.Distance.Y)) * 100.0f;
		const FVector Where = Listener + FVector(FMath::Cos(Angle) * Distance, FMath::Sin(Angle) * Distance, 0.0f);
		Play(Channel.Sounds[FMath::RandRange(0, Channel.Sounds.Num() - 1)], &Where, 1.0f, 1.0f, false, true);
		const FIntVector4& P = Channel.Period;
		State.NextTime = Now + FMath::Max(1.0, P.Z < P.W ? RandomRange(P.Z, P.W) : RandomRange(P.X, P.Y));
	}
}

void UNoolithSoundSubsystem::LoadEnvironments()
{
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(GetWorld());
	if (!Assets)
	{
		return;
	}
	const FString File = FPaths::Combine(Assets->GetGameDataDir(), TEXT("senvironment.xr"));
	if (File == EnvironmentsFile)
	{
		return;
	}
	EnvironmentsFile = File;
	Environments.reset();
	ReverbEffects.Reset();
	TArray<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *File))
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: %s not found; no reverb."), *File);
		return;
	}
	Environments.reset(noolith_sound_environments_load(NoolithStr{reinterpret_cast<const char*>(Bytes.GetData()), static_cast<size_t>(Bytes.Num())}));
	if (!Environments)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: senvironment.xr: %s"), *NoolithToString(noolith_last_error()));
		return;
	}
	UE_LOG(LogNoolith, Log, TEXT("Noolith: %d sound environments"), static_cast<int32>(noolith_sound_environments_count(Environments.get())));
}

UReverbEffect* UNoolithSoundSubsystem::GetReverb(int32 Preset)
{
	if (!Environments || Preset < 0 || static_cast<size_t>(Preset) >= noolith_sound_environments_count(Environments.get()))
	{
		return nullptr;
	}
	if (const TObjectPtr<UReverbEffect>* Found = ReverbEffects.Find(Preset))
	{
		return *Found;
	}
	NoolithReverb R = {};
	if (!noolith_sound_environments_reverb(Environments.get(), static_cast<size_t>(Preset), &R))
	{
		return nullptr;
	}
	UReverbEffect* Effect = nullptr;
	if (!R.silent)
	{
		Effect = NewObject<UReverbEffect>(this);
		Effect->Density = R.density;
		Effect->Diffusion = R.diffusion;
		Effect->Gain = R.gain;
		Effect->GainHF = R.gain_hf;
		Effect->DecayTime = R.decay_time;
		Effect->DecayHFRatio = R.decay_hf_ratio;
		Effect->ReflectionsGain = R.reflections_gain;
		Effect->ReflectionsDelay = R.reflections_delay;
		Effect->LateGain = R.late_gain;
		Effect->LateDelay = R.late_delay;
		Effect->AirAbsorptionGainHF = R.air_absorption_gain_hf;
	}
	ReverbEffects.Add(Preset, Effect);
	return Effect;
}

FString UNoolithSoundSubsystem::GuessEnvironment(const FVector& Listener) const
{
	// No level.snd_env (most shipped levels): judge the space from traces against the level
	// collision. A roof close above and walls all round is inside; then size and shape pick the
	// preset. Open ground gets noolith.ReverbOutdoor, or a yard's echo when buildings are close.
	UWorld* World = GetWorld();
	if (!World)
	{
		return FString();
	}
	FCollisionQueryParams Params(SCENE_QUERY_STAT(NoolithReverb), false);
	if (const APlayerController* PC = World->GetFirstPlayerController())
	{
		Params.AddIgnoredActor(PC->GetPawn());
	}
	auto Trace = [&](const FVector& Direction, float Range) -> float
	{
		FHitResult Hit;
		return World->LineTraceSingleByChannel(Hit, Listener, Listener + Direction * Range, ECC_Visibility, Params)
			? static_cast<float>(Hit.Distance) : TNumericLimits<float>::Max();
	};
	const float Ceiling = Trace(FVector::UpVector, 3000.0f);
	float Dist[8];
	int32 Walls = 0;
	float Sum = 0.0f;
	for (int32 i = 0; i < 8; ++i)
	{
		const float A = 2.0f * UE_PI * i / 8.0f;
		Dist[i] = Trace(FVector(FMath::Cos(A), FMath::Sin(A), 0.0f), 4000.0f);
		if (Dist[i] < 2500.0f)
		{
			++Walls;
			Sum += Dist[i];
		}
	}
	const bool bRoof = Ceiling < 1200.0f;
	if (bRoof && Walls >= 6)
	{
		const float Average = Sum / Walls;
		float MinPair = TNumericLimits<float>::Max(), MaxPair = 0.0f;
		for (int32 i = 0; i < 4; ++i)
		{
			const float Pair = FMath::Min(Dist[i], 4000.0f) + FMath::Min(Dist[i + 4], 4000.0f);
			MinPair = FMath::Min(MinPair, Pair);
			MaxPair = FMath::Max(MaxPair, Pair);
		}
		if (MinPair < 500.0f && MaxPair > 2000.0f)
		{
			return TEXT("long_corridor");
		}
		if (Average < 300.0f)
		{
			return TEXT("room");
		}
		if (Ceiling > 600.0f || Average > 1000.0f)
		{
			return TEXT("plant");
		}
		return TEXT("house");
	}
	if (Walls >= 3)
	{
		return TEXT("yard");
	}
	return CVarNoolithReverbOutdoor.GetValueOnGameThread();
}

void UNoolithSoundSubsystem::UpdateReverb(double Now)
{
	UWorld* World = GetWorld();
	const APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
	if (!PC || !PC->PlayerCameraManager || Now < NextReverbTime)
	{
		return;
	}
	NextReverbTime = Now + 0.25;
	LoadEnvironments();
	const float Strength = FMath::Clamp(CVarNoolithReverb.GetValueOnGameThread(), 0.0f, 2.0f);
	const FVector Listener = PC->PlayerCameraManager->GetCameraLocation();

	int32 Preset = INDEX_NONE;
	if (Environments && Strength > 0.0f)
	{
		if (EnvironmentGeometry && noolith_sound_environment_geometry_triangle_count(EnvironmentGeometry.get()) > 0)
		{
			// The query takes X-Ray space (metres).
			const float P[3] = {static_cast<float>(Listener.Y) * 0.01f, static_cast<float>(Listener.Z) * 0.01f, static_cast<float>(Listener.X) * 0.01f};
			Preset = noolith_sound_environment_geometry_query(EnvironmentGeometry.get(), P);
		}
		else if (FVector::DistSquared(Listener, LastReverbListener) > 100.0f * 100.0f || CurrentEnv == INDEX_NONE)
		{
			// The traces only need redoing once the listener has moved a metre.
			LastReverbListener = Listener;
			const FString Name = GuessEnvironment(Listener);
			const FNoolithUtf8 NameText(Name);
			Preset = Name.IsEmpty() ? INDEX_NONE : noolith_sound_environments_index_of(Environments.get(), NameText.Str());
		}
		else
		{
			Preset = CurrentEnv;
		}
	}
	static const FName Tag(TEXT("NoolithEnvironment"));
	if (Preset == CurrentEnv && FMath::IsNearlyEqual(AppliedReverbStrength, Strength))
	{
		return;
	}
	CurrentEnv = Preset;
	AppliedReverbStrength = Strength;
	NoolithSoundEnvironment Env = {};
	CurrentEnvName = Environments && Preset >= 0 && noolith_sound_environments_get(Environments.get(), static_cast<size_t>(Preset), &Env)
		? NoolithToString(Env.name) : FString();
	if (UReverbEffect* Effect = Strength > 0.0f ? GetReverb(Preset) : nullptr)
	{
		UGameplayStatics::ActivateReverbEffect(World, Effect, Tag, 1.0f, FMath::Clamp(0.5f * Strength, 0.0f, 1.0f), 1.0f);
	}
	else
	{
		UGameplayStatics::DeactivateReverbEffect(World, Tag);
	}
	UE_LOG(LogNoolith, Verbose, TEXT("Noolith: sound environment %s"), CurrentEnvName.IsEmpty() ? TEXT("(none)") : *CurrentEnvName);
}

FString UNoolithSoundSubsystem::PlayFootstep(const FVector& Foot, ENoolithStep Kind, float Volume)
{
	UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(GetWorld());
	// CPHSimpleCharacter::update_last_material: a ray from half a metre above the feet down to half a
	// metre below; the first surface that isn't an invisible wall, so wading gives water steps and
	// walking through bushes bush steps. Nothing there: the last material picked stays.
	FNoolithSurfaceHit Surface;
	if (!Surfaces)
	{
		return FString();
	}
	if (Surfaces->FindSurface(Foot, 50.0f, 50.0f, Surface, ENoolithSurfaceSkip::ActorObstacle))
	{
		LastPickedMaterial = Surface.MaterialIndex;
		LastPickedName = Surface.MaterialName;
	}
	else if (LastPickedMaterial != INDEX_NONE)
	{
		Surface.MaterialIndex = LastPickedMaterial;
		Surface.MaterialName = LastPickedName;
		Surface.GroundZ = static_cast<float>(Foot.Z);
	}
	else
	{
		return FString();
	}
	// CMaterialManager::update: the pair of the actor's own material and the one underfoot.
	const int32 Actor = Surfaces->FindMaterial(TEXT("creatures\\actor"));
	int32 Under = Surface.MaterialIndex;
	TArray<FString> StepSounds, BreakingSounds;
	bool bPair = Surfaces->GetPairList(Actor, Under, NOOLITH_PAIR_STEP_SOUNDS, StepSounds);
	if (!bPair || StepSounds.Num() == 0)
	{
		Under = Surfaces->FindMaterial(TEXT("default"));
		bPair = Surfaces->GetPairList(Actor, Under, NOOLITH_PAIR_STEP_SOUNDS, StepSounds);
	}
	if (!bPair)
	{
		return Surface.MaterialName;
	}
	if (Kind == ENoolithStep::Run)
	{
		Surfaces->GetPairList(Actor, Under, NOOLITH_PAIR_BREAKING_SOUNDS, BreakingSounds);
	}
	const TArray<FString>& Sounds = Kind == ENoolithStep::Run && BreakingSounds.Num() > 0 ? BreakingSounds : StepSounds;
	if (Sounds.Num() == 0)
	{
		return Surface.MaterialName;
	}
	// A different sound from last time (step_manager.cpp does the same).
	int32 Index = FMath::RandRange(0, Sounds.Num() - 1);
	if (Sounds.Num() > 1 && Surface.MaterialIndex == LastStepMaterial && Index == LastStepSound)
	{
		Index = (Index + 1 + FMath::RandRange(0, Sounds.Num() - 2)) % Sounds.Num();
	}
	LastStepSound = Index;
	LastStepMaterial = Surface.MaterialIndex;

	const float KindVolume = Kind == ENoolithStep::Crouch ? 0.5f : Kind == ENoolithStep::Land ? 1.3f : Kind == ENoolithStep::Run ? 1.15f : 1.0f;
	const FVector Where(Foot.X, Foot.Y, Surface.GroundZ + 10.0f);
	Play(Sounds[Index], &Where, Volume * KindVolume * CVarNoolithFootstepVolume.GetValueOnGameThread());
	return Surface.MaterialName;
}

void UNoolithSoundSubsystem::Tick(float DeltaTime)
{
	Super::Tick(DeltaTime);
	UWorld* World = GetWorld();
	if (!World || !World->HasBegunPlay())
	{
		return;
	}
	const double Now = World->GetTimeSeconds();
	const UNoolithEnvironmentSubsystem* Environment = UNoolithEnvironmentSubsystem::Get(World);
	UpdateStaticSounds(Now, Environment ? Environment->GetTimeOfDay() * 1000.0f : 0.0f);
	UpdateAmbient(Now);
	UpdateReverb(Now);
}

static FAutoConsoleCommandWithWorldAndArgs GNoolithPlaySound(
	TEXT("noolith.PlaySound"),
	TEXT("noolith.PlaySound <path> - play a game sound in front of the player, e.g. noolith.PlaySound ambient\\\\random\\\\new_drone1"),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		UNoolithSoundSubsystem* Sound = UNoolithSoundSubsystem::Get(World);
		const APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
		if (!Sound || Args.Num() == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Usage (while playing): noolith.PlaySound <path>"));
			return;
		}
		if (PC && PC->PlayerCameraManager)
		{
			const FVector Where = PC->PlayerCameraManager->GetCameraLocation() + PC->PlayerCameraManager->GetCameraRotation().Vector() * 200.0f;
			if (!Sound->Play(Args[0], &Where))
			{
				UE_LOG(LogNoolith, Warning, TEXT("Noolith: can't play %s"), *Args[0]);
			}
		}
	}));

static FAutoConsoleCommandWithWorld GNoolithSoundEnv(
	TEXT("noolith.SoundEnv"),
	TEXT("Show the sound environment (reverb preset) at the player and the surface underfoot."),
	FConsoleCommandWithWorldDelegate::CreateLambda([](UWorld* World)
	{
		UNoolithSoundSubsystem* Sound = UNoolithSoundSubsystem::Get(World);
		UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(World);
		const APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
		const APawn* Pawn = PC ? PC->GetPawn() : nullptr;
		if (!Sound || !Pawn)
		{
			UE_LOG(LogNoolith, Warning, TEXT("noolith.SoundEnv works while playing."));
			return;
		}
		FNoolithSurfaceHit Hit;
		const bool bSurface = Surfaces && Surfaces->FindSurface(Pawn->GetActorLocation(), 50.0f, 300.0f, Hit);
		UE_LOG(LogNoolith, Display, TEXT("Noolith: sound environment '%s', surface %s%s"),
			*Sound->GetCurrentEnvironment(), bSurface ? *Hit.MaterialName : TEXT("(none)"),
			Surfaces && !Surfaces->HasMaterials() ? TEXT(" (level converted before surface materials: convert it again)") : TEXT(""));
	}));

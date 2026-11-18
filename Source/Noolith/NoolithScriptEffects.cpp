#include "NoolithScriptEffects.h"

#include "Components/AudioComponent.h"
#include "Engine/World.h"
#include "NoolithLog.h"
#include "NoolithParticles.h"
#include "NoolithSound.h"

#include "NoolithData/Particles.h"

FNoolithScriptEffects::FNoolithScriptEffects(UWorld* InWorld) : World(InWorld)
{
	TickHandle = FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateRaw(this, &FNoolithScriptEffects::Tick));
}

FNoolithScriptEffects::~FNoolithScriptEffects()
{
	FTSTicker::GetCoreTicker().RemoveTicker(TickHandle);
	for (TPair<uint32, FSound>& Pair : Sounds)
	{
		for (FPart& Part : Pair.Value.Parts)
		{
			if (UAudioComponent* Component = Part.Component.Get())
			{
				Component->Stop();
			}
		}
	}
	for (TPair<uint32, TWeakObjectPtr<ANoolithParticles>>& Pair : Particles)
	{
		if (ANoolithParticles* Effect = Pair.Value.Get())
		{
			Effect->Destroy();
		}
	}
}

uint32 FNoolithScriptEffects::NewHandle()
{
	const uint32 Handle = NextHandle++;
	if (NextHandle == 0)
	{
		NextHandle = 1;
	}
	return Handle;
}

// ---- Sounds -------------------------------------------------------------------------------------

uint32 FNoolithScriptEffects::StartSound(const FNoolithScriptSound& Params)
{
	UWorld* Level = World.Get();
	UNoolithSoundSubsystem* Audio = Level ? UNoolithSoundSubsystem::Get(Level) : nullptr;
	if (!Audio)
	{
		return 0;
	}
	FSound Sound;
	Sound.Params = Params;
	// The sound, then its tails one after another (a loop never ends, so it has none).
	TArray<FString> Names;
	Names.Add(Params.Name);
	if (!Params.bLooped)
	{
		Names.Append(Params.Tails);
	}
	const double Now = Level->GetTimeSeconds();
	double At = Now + FMath::Max(Params.Delay, 0.0f);
	for (const FString& Name : Names)
	{
		const TSharedPtr<const FNoolithSoundData> Data = Audio->LoadSound(Name);
		if (!Data.IsValid())
		{
			continue;
		}
		FPart& Part = Sound.Parts.AddDefaulted_GetRef();
		Part.Name = Name;
		Part.StartAt = At;
		At += Data->Seconds();
	}
	if (Sound.Parts.Num() == 0)
	{
		return 0;
	}
	const uint32 Handle = NewHandle();
	FSound& Added = Sounds.Add(Handle, MoveTemp(Sound));
	if (Added.Parts[0].StartAt <= Now)
	{
		StartPart(Added, 0);
	}
	return Handle;
}

void FNoolithScriptEffects::StartPart(FSound& Sound, int32 Index)
{
	FPart& Part = Sound.Parts[Index];
	Part.bStarted = true;
	UNoolithSoundSubsystem* Audio = UNoolithSoundSubsystem::Get(World.Get());
	if (!Audio)
	{
		return;
	}
	const FNoolithScriptSound& Params = Sound.Params;
	// ref_sound: a stereo file always plays 2D.
	const TSharedPtr<const FNoolithSoundData> Data = Audio->LoadSound(Part.Name);
	const bool b3D = Params.bPositioned && Data.IsValid() && Data->Channels == 1;
	UAudioComponent* Component = Audio->Play(Part.Name, b3D ? &Params.Position : nullptr, 1.0f, Params.Frequency, Params.bLooped && Index == 0);
	if (!Component)
	{
		return;
	}
	Part.UnitVolume = Component->VolumeMultiplier;
	Component->SetVolumeMultiplier(Part.UnitVolume * Params.Volume);
	if (b3D && Params.MaxDistance > 0.0f)
	{
		Audio->SetDistances(Component, Params.MinDistance, Params.MaxDistance);
	}
	Part.Component = Component;
}

bool FNoolithScriptEffects::IsPartPlaying(const FPart& Part)
{
	if (!Part.bStarted)
	{
		return true; // waiting for its turn
	}
	const UAudioComponent* Component = Part.Component.Get();
	return Component && Component->IsPlaying();
}

void FNoolithScriptEffects::UpdateSound(uint32 Handle, const FNoolithScriptSound& Params)
{
	FSound* Sound = Sounds.Find(Handle);
	if (!Sound)
	{
		return;
	}
	Sound->Params.Position = Params.Position;
	Sound->Params.Volume = Params.Volume;
	Sound->Params.Frequency = Params.Frequency;
	Sound->Params.MinDistance = Params.MinDistance;
	Sound->Params.MaxDistance = Params.MaxDistance;
	UNoolithSoundSubsystem* Audio = UNoolithSoundSubsystem::Get(World.Get());
	for (FPart& Part : Sound->Parts)
	{
		UAudioComponent* Component = Part.Component.Get();
		if (!Component)
		{
			continue;
		}
		if (Sound->Params.bPositioned)
		{
			Component->SetWorldLocation(Params.Position);
			if (Audio && Params.MaxDistance > 0.0f)
			{
				Audio->SetDistances(Component, Params.MinDistance, Params.MaxDistance);
			}
		}
		Component->SetVolumeMultiplier(Part.UnitVolume * Params.Volume);
		Component->SetPitchMultiplier(Params.Frequency);
	}
}

void FNoolithScriptEffects::StopSound(uint32 Handle, bool bDeferred)
{
	FSound Sound;
	if (!Sounds.RemoveAndCopyValue(Handle, Sound))
	{
		return;
	}
	for (FPart& Part : Sound.Parts)
	{
		if (UAudioComponent* Component = Part.Component.Get())
		{
			if (bDeferred)
			{
				Component->FadeOut(0.2f, 0.0f);
			}
			else
			{
				Component->Stop();
			}
		}
	}
}

bool FNoolithScriptEffects::IsSoundPlaying(uint32 Handle)
{
	const FSound* Sound = Sounds.Find(Handle);
	if (!Sound)
	{
		return false;
	}
	for (const FPart& Part : Sound->Parts)
	{
		if (IsPartPlaying(Part))
		{
			return true;
		}
	}
	return false;
}

uint32 FNoolithScriptEffects::GetSoundLengthMs(const FString& Name)
{
	UNoolithSoundSubsystem* Audio = UNoolithSoundSubsystem::Get(World.Get());
	const TSharedPtr<const FNoolithSoundData> Data = Audio ? Audio->LoadSound(Name) : nullptr;
	return Data.IsValid() ? static_cast<uint32>(Data->Seconds() * 1000.0f) : 0u;
}

bool FNoolithScriptEffects::Tick(float /*DeltaTime*/)
{
	const UWorld* Level = World.Get();
	if (!Level || Level->bIsTearingDown)
	{
		return true;
	}
	// The parts whose turn has come start; the sounds that have ended go.
	const double Now = Level->GetTimeSeconds();
	for (auto It = Sounds.CreateIterator(); It; ++It)
	{
		FSound& Sound = It.Value();
		bool bPlaying = false;
		for (int32 Index = 0; Index < Sound.Parts.Num(); ++Index)
		{
			if (!Sound.Parts[Index].bStarted && Sound.Parts[Index].StartAt <= Now)
			{
				StartPart(Sound, Index);
			}
			bPlaying |= IsPartPlaying(Sound.Parts[Index]);
		}
		if (!bPlaying)
		{
			It.RemoveCurrent();
		}
	}
	for (auto It = Particles.CreateIterator(); It; ++It)
	{
		if (!It.Value().IsValid())
		{
			It.RemoveCurrent();
		}
	}
	return true;
}

// ---- Particle effects ---------------------------------------------------------------------------

uint32 FNoolithScriptEffects::StartParticles(const FString& Name, const FVector& Position)
{
	UWorld* Level = World.Get();
	if (!Level || Name.IsEmpty())
	{
		return 0;
	}
	FActorSpawnParameters Params;
	Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
	ANoolithParticles* Effect = Level->SpawnActor<ANoolithParticles>(ANoolithParticles::StaticClass(), FTransform(Position), Params);
	if (!Effect)
	{
		return 0;
	}
	if (!Effect->Play(Name, false))
	{
		UE_LOG(LogNoolith, Verbose, TEXT("Scripts: no particle effect %s"), *Name);
		Effect->Destroy();
		return 0;
	}
	const uint32 Handle = NewHandle();
	Particles.Add(Handle, Effect);
	return Handle;
}

void FNoolithScriptEffects::MoveParticles(uint32 Handle, const FVector& Position)
{
	if (const TWeakObjectPtr<ANoolithParticles>* Found = Particles.Find(Handle))
	{
		if (ANoolithParticles* Effect = Found->Get())
		{
			Effect->SetActorLocation(Position);
		}
	}
}

void FNoolithScriptEffects::StopParticles(uint32 Handle, bool bDeferred)
{
	TWeakObjectPtr<ANoolithParticles> Effect;
	if (Particles.RemoveAndCopyValue(Handle, Effect) && Effect.IsValid())
	{
		// It goes by itself once its particles have.
		Effect->Stop(bDeferred);
	}
}

void FNoolithScriptEffects::RemoveParticles(uint32 Handle)
{
	TWeakObjectPtr<ANoolithParticles> Effect;
	if (Particles.RemoveAndCopyValue(Handle, Effect) && Effect.IsValid())
	{
		Effect->Destroy();
	}
}

bool FNoolithScriptEffects::AreParticlesPlaying(uint32 Handle)
{
	const TWeakObjectPtr<ANoolithParticles>* Found = Particles.Find(Handle);
	return Found && Found->IsValid();
}

bool FNoolithScriptEffects::AreParticlesLooped(const FString& Name)
{
	// CParticleEffect::IsLooped: no time limit; a group, likewise.
	const std::shared_ptr<noolith::ParticleLibrary> Library = ANoolithParticles::GetLibrary(World.Get());
	if (!Library)
	{
		return false;
	}
	const std::string Key = TCHAR_TO_UTF8(*Name);
	if (const noolith::ParticleEffectDef* Effect = Library->FindEffect(Key))
	{
		return (Effect->flags & noolith::ParticleEffectDef::TimeLimit) == 0;
	}
	if (const noolith::ParticleGroupDef* Group = Library->FindGroup(Key))
	{
		return Group->timeLimit <= 0.0f;
	}
	return false;
}

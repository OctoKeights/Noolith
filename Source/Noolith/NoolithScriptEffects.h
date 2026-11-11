#pragma once

#include "CoreMinimal.h"
#include "Containers/Ticker.h"
#include "NoolithScriptEngine.h"

class ANoolithParticles;
class UAudioComponent;
class UWorld;

/**
 * The scripts' sound_object and particles_object on the level (X-Ray's CScriptSound and
 * CScriptParticles): sounds through UNoolithSoundSubsystem, a delay and attach_tail's tails waiting
 * their turn on the level's clock (it stops while the game is paused), and effects as
 * ANoolithParticles. What it still plays stops when it goes with the level.
 */
class FNoolithScriptEffects : public INoolithScriptEffects
{
public:
	explicit FNoolithScriptEffects(UWorld* InWorld);
	virtual ~FNoolithScriptEffects() override;

	virtual uint32 StartSound(const FNoolithScriptSound& Sound) override;
	virtual void UpdateSound(uint32 Handle, const FNoolithScriptSound& Sound) override;
	virtual void StopSound(uint32 Handle, bool bDeferred) override;
	virtual bool IsSoundPlaying(uint32 Handle) override;
	virtual uint32 GetSoundLengthMs(const FString& Name) override;
	virtual uint32 StartParticles(const FString& Name, const FVector& Position) override;
	virtual void MoveParticles(uint32 Handle, const FVector& Position) override;
	virtual void StopParticles(uint32 Handle, bool bDeferred) override;
	virtual void RemoveParticles(uint32 Handle) override;
	virtual bool AreParticlesPlaying(uint32 Handle) override;
	virtual bool AreParticlesLooped(const FString& Name) override;

private:
	/** One file of a sound: the sound itself, then each tail. */
	struct FPart
	{
		FString Name;
		double StartAt = 0.0; // the level's time
		bool bStarted = false;
		float UnitVolume = 1.0f; // the component's volume at the scripts' volume 1
		TWeakObjectPtr<UAudioComponent> Component;
	};
	struct FSound
	{
		FNoolithScriptSound Params;
		TArray<FPart> Parts;
	};

	bool Tick(float DeltaTime);
	void StartPart(FSound& Sound, int32 Index);
	static bool IsPartPlaying(const FPart& Part);
	uint32 NewHandle();

	TWeakObjectPtr<UWorld> World;
	TMap<uint32, FSound> Sounds;
	TMap<uint32, TWeakObjectPtr<ANoolithParticles>> Particles;
	uint32 NextHandle = 1;
	FTSTicker::FDelegateHandle TickHandle;
};

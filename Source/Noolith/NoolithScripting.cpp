#include "NoolithScripting.h"

#include "Camera/PlayerCameraManager.h"
#include "Components/CapsuleComponent.h"
#include "Engine/World.h"
#include "GameFramework/Character.h"
#include "GameFramework/PlayerController.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "HAL/PlatformTime.h"
#include "Containers/Ticker.h"
#include "Misc/DateTime.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Misc/ScopeExit.h"
#include "EngineUtils.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithProgress.h"
#include "NoolithCombat.h"
#include "NoolithEnvironment.h"
#include "NoolithLevelActor.h"
#include "NoolithPopulation.h"
#include "NoolithScriptEffects.h"
#include "NoolithSkeletal.h"
#include "NoolithSurfaces.h"

namespace NoolithScriptingDetail
{
	TUniquePtr<FNoolithScriptEngine> Engine;
	/** Counts the engines made, so objects of one that's gone are never touched. */
	uint32 Generation = 0;
	/** The world running a game on the engine (one at a time). */
	TWeakObjectPtr<UNoolithScriptSubsystem> GameOwner;

	TAutoConsoleVariable<int32> CVarScripts(
		TEXT("noolith.Scripts"), 1,
		TEXT("1: the game's scripts start a game when a level is built and the actor's script runs every frame. 0: they don't run."));

	TAutoConsoleVariable<int32> CVarALife(
		TEXT("noolith.ALife"), 1,
		TEXT("1: the people and monsters come from the game's A-Life simulation (all.spawn and the scripts' squads), onto the level as ")
		TEXT("they switch online around the player. 0: they stand where the game starts them (noolith.LevelPeople). Applies to levels loaded afterwards."));

	TAutoConsoleVariable<int32> CVarScriptProfile(
		TEXT("noolith.ScriptProfile"), 0,
		TEXT("1: profile the game's scripts while they start a game on each level loaded (the busiest functions and lines in the log, the call ")
		TEXT("stacks in Saved/Profiling/Noolith for flame graph tools). noolith.ScriptProfileNow profiles play."));

	/**
	 * Stops the scripts' profile and reports it: the summary in the log, the call stacks in
	 * Saved/Profiling/Noolith/scripts_<What>_<time>.folded (speedscope, flamegraph.pl).
	 */
	void ReportScriptProfile(FNoolithScriptEngine& Scripts, const FString& What, double WallSeconds = 0.0, uint64 Frames = 0)
	{
		FString Summary, Folded;
		const int32 Samples = Scripts.StopProfile(Summary, Folded);
		if (Samples == 0)
		{
			UE_LOG(LogNoolith, Display, TEXT("Script profile (%s): no samples (the scripts didn't run)"), *What);
			return;
		}
		const FString File = FPaths::ConvertRelativePathToFull(FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Profiling"), TEXT("Noolith"),
			FString::Printf(TEXT("scripts_%s_%s.folded"), *What, *FDateTime::Now().ToString(TEXT("%Y%m%d_%H%M%S")))));
		FFileHelper::SaveStringToFile(Folded, *File, FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);
		UE_LOG(LogNoolith, Display, TEXT("Script profile (%s), call stacks in %s:"), *What, *File);
		if (WallSeconds > 0.0)
		{
			// A sample every millisecond the scripts ran.
			UE_LOG(LogNoolith, Display, TEXT("  The scripts ran about %d ms of %.0f s (%.1f%%)"), Samples, WallSeconds, Samples / (10.0 * WallSeconds));
			if (Frames > 0)
			{
				UE_LOG(LogNoolith, Display, TEXT("  %llu frames (%.0f a second): about %.2f ms of scripts a frame"), Frames, Frames / WallSeconds,
					static_cast<double>(Samples) / static_cast<double>(Frames));
			}
		}
		TArray<FString> Lines;
		Summary.ParseIntoArrayLines(Lines);
		for (const FString& Line : Lines)
		{
			UE_LOG(LogNoolith, Display, TEXT("  %s"), *Line);
		}
	}

	TAutoConsoleVariable<int32> CVarScriptLog(
		TEXT("noolith.ScriptLog"), 0,
		TEXT("1: show what the game's scripts print (print, printf, log) in the log. 0: keep it out (Verbose)."));

	void ScriptPrint(const FString& Line)
	{
		if (CVarScriptLog.GetValueOnGameThread() != 0)
		{
			UE_LOG(LogNoolithScript, Log, TEXT("%s"), *Line);
		}
		else
		{
			UE_LOG(LogNoolithScript, Verbose, TEXT("%s"), *Line);
		}
	}

	FNoolithScriptEngine* ForWorld(UWorld* World, FOutputDevice& Ar)
	{
		UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World);
		if (!Assets)
		{
			Ar.Log(TEXT("No game instance (start Play first)."));
			return nullptr;
		}
		return NoolithGetScripts(Assets->GetGameDataDir());
	}
}

FNoolithScriptEngine* NoolithGetScripts(const FString& GameDataDir)
{
	using namespace NoolithScriptingDetail;
	if (!Engine || Engine->GetDataDir() != GameDataDir)
	{
		Engine.Reset(); // the previous game's first: one engine at a time
		++Generation;
		Engine = MakeUnique<FNoolithScriptEngine>(GameDataDir);
		Engine->PrintHandler = &ScriptPrint;
		if (Engine->IsValid())
		{
			const double StartTime = FPlatformTime::Seconds();
			const bool bOk = Engine->Start();
			UE_LOG(LogNoolithScript, Verbose, TEXT("Script engine started in %.2f s%s."), FPlatformTime::Seconds() - StartTime,
				bOk ? TEXT("") : TEXT(", with errors"));
		}
	}
	return Engine->IsValid() ? Engine.Get() : nullptr;
}

void NoolithResetScripts()
{
	NoolithScriptingDetail::Engine.Reset();
	++NoolithScriptingDetail::Generation;
}

UNoolithScriptSubsystem* UNoolithScriptSubsystem::Get(const UWorld* World)
{
	return World ? World->GetSubsystem<UNoolithScriptSubsystem>() : nullptr;
}

bool UNoolithScriptSubsystem::WillRunALife(const FString& GameDataDir)
{
	using namespace NoolithScriptingDetail;
	return CVarScripts.GetValueOnGameThread() != 0 && CVarALife.GetValueOnGameThread() != 0 &&
		IFileManager::Get().DirectoryExists(*FPaths::Combine(GameDataDir, TEXT("scripts"))) &&
		IFileManager::Get().FileExists(*FPaths::Combine(GameDataDir, TEXT("spawns"), TEXT("all.spawn")));
}

bool UNoolithScriptSubsystem::DoesSupportWorldType(const EWorldType::Type WorldType) const
{
	return WorldType == EWorldType::Game || WorldType == EWorldType::PIE;
}

TStatId UNoolithScriptSubsystem::GetStatId() const
{
	RETURN_QUICK_DECLARE_CYCLE_STAT(UNoolithScriptSubsystem, STATGROUP_Tickables);
}

FNoolithScriptEngine* UNoolithScriptSubsystem::GetEngine() const
{
	using namespace NoolithScriptingDetail;
	return EngineGeneration != 0 && EngineGeneration == Generation ? Engine.Get() : nullptr;
}

bool UNoolithScriptSubsystem::GetPlayer(FVector& Position, FVector& Direction) const
{
	Position = FVector::ZeroVector;
	Direction = FVector::ForwardVector;
	const UWorld* World = GetWorld();
	APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
	const APawn* Pawn = PC ? PC->GetPawn() : nullptr;
	if (!Pawn)
	{
		return false;
	}
	// X-Ray's actor position is at its feet; its direction the way the body faces.
	Position = Pawn->GetActorLocation();
	if (const ACharacter* Character = Cast<ACharacter>(Pawn))
	{
		if (const UCapsuleComponent* Capsule = Character->GetCapsuleComponent())
		{
			Position.Z -= Capsule->GetScaledCapsuleHalfHeight();
		}
	}
	Direction = FRotator(0.0f, PC->GetControlRotation().Yaw, 0.0f).Vector();
	return true;
}

FNoolithScriptEngine* UNoolithScriptSubsystem::Acquire(bool bNewGame)
{
	using namespace NoolithScriptingDetail;
	if (CVarScripts.GetValueOnGameThread() == 0)
	{
		return nullptr;
	}
	// One game world at a time (a second PIE client doesn't take the scripts from the first).
	if (GameOwner.IsValid() && GameOwner.Get() != this && GameOwner->GetEngine())
	{
		UE_LOG(LogNoolithScript, Warning, TEXT("The game's scripts already run in %s; %s goes without them."),
			*GetNameSafe(GameOwner->GetWorld()), *GetNameSafe(GetWorld()));
		return nullptr;
	}
	UWorld* World = GetWorld();
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World);
	if (!Assets)
	{
		return nullptr;
	}
	const FString DataDir = Assets->GetGameDataDir();
	if (!IFileManager::Get().DirectoryExists(*FPaths::Combine(DataDir, TEXT("scripts"))))
	{
		return nullptr; // a game converted without its scripts
	}

	// Every level built starts the scripts from the beginning, as X-Ray does when it loads a level.
	if (bNewGame && Engine && Engine->GetDataDir() == DataDir && Engine->HasStartedGame())
	{
		NoolithResetScripts();
	}
	FNoolithScriptEngine* Scripts = NoolithGetScripts(DataDir);
	if (!Scripts || !Scripts->IsStarted())
	{
		return nullptr;
	}
	EngineGeneration = Generation;
	GameOwner = this;
	return Scripts;
}

void UNoolithScriptSubsystem::LevelStarted(const FString& LevelName)
{
	using namespace NoolithScriptingDetail;
	Stop();
	// The level left its people to the simulation: without one (the scripts off or failing, no
	// all.spawn read), they stand where the game starts them after all.
	ON_SCOPE_EXIT
	{
		if (!bALife)
		{
			for (TActorIterator<ANoolithLevelActor> It(GetWorld()); It; ++It)
			{
				It->AddLevelPeople();
			}
		}
	};
	FNoolithScriptEngine* Scripts = nullptr;
	{
		const FNoolithLoadTimer Timer(TEXT("scripts: start the script engine (Acquire)"));
		Scripts = Acquire(true);
	}
	if (!Scripts)
	{
		return;
	}
	Level = LevelName;

	const TWeakObjectPtr<UWorld> WeakWorld(GetWorld());
	Scripts->TimeOfDay = [WeakWorld]()
	{
		const UNoolithEnvironmentSubsystem* Environment = UNoolithEnvironmentSubsystem::Get(WeakWorld.Get());
		return Environment ? Environment->GetTimeOfDay() : 9.0f * 3600.0f;
	};
	Scripts->Camera = [WeakWorld](FNoolithScriptView& View)
	{
		const UWorld* CameraWorld = WeakWorld.Get();
		const APlayerController* PC = CameraWorld ? CameraWorld->GetFirstPlayerController() : nullptr;
		const APlayerCameraManager* CameraManager = PC ? PC->PlayerCameraManager.Get() : nullptr;
		if (!CameraManager)
		{
			return false;
		}
		View.Position = CameraManager->GetCameraLocation();
		View.Rotation = CameraManager->GetCameraRotation();
		View.Fov = CameraManager->GetFOVAngle();
		int32 Width = 0, Height = 0;
		PC->GetViewportSize(Width, Height);
		View.ViewportSize = FIntPoint(Width, Height);
		return true;
	};
	// level.set_weather: the scripts' weather manager drives the environment from here on.
	Scripts->WeatherHandler = [WeakWorld](const FString& Name, bool bNow)
	{
		UNoolithEnvironmentSubsystem* Environment = UNoolithEnvironmentSubsystem::Get(WeakWorld.Get());
		return Environment && Environment->SetScriptWeather(Name, bNow);
	};
	Scripts->WeatherNameGetter = [WeakWorld]()
	{
		const UNoolithEnvironmentSubsystem* Environment = UNoolithEnvironmentSubsystem::Get(WeakWorld.Get());
		return Environment ? Environment->GetWeatherName() : FString();
	};
	const TWeakObjectPtr<UNoolithScriptSubsystem> WeakThis(this);
	Scripts->InputHandler = [WeakThis](bool bEnabled)
	{
		if (UNoolithScriptSubsystem* Self = WeakThis.Get())
		{
			Self->SetPlayerInput(bEnabled);
		}
	};
	// Post-process effectors (anims\*.ppe): the script engine plays them; what the scripts ask for is noted.
	Scripts->PostEffectHandler = [](int32 Id, const FString& File, bool bLoop)
	{
		if (File.IsEmpty())
		{
			UE_LOG(LogNoolith, Verbose, TEXT("Scripts: post-process effector %d off"), Id);
		}
		else
		{
			UE_LOG(LogNoolith, Verbose, TEXT("Scripts: post-process effector %d %s%s"), Id, *File, bLoop ? TEXT(" looped") : TEXT(""));
		}
	};
	// sound_object and particles_object play on this level.
	Scripts->Effects = MakeShared<FNoolithScriptEffects>(GetWorld());
	Scripts->SetLevelName(LevelName);

	const bool bProfile = CVarScriptProfile.GetValueOnGameThread() != 0;
	if (bProfile)
	{
		Scripts->StartProfile();
	}
	FString Error;
	{
		const FNoolithLoadTimer Timer(TEXT("scripts: start a game (StartGame)"));
		if (!Scripts->StartGame(Error))
		{
			UE_LOG(LogNoolithScript, Error, TEXT("The scripts' start of a game: %s"), *Error);
		}
	}

	FVector Position, Direction;
	GetPlayer(Position, Direction);
	{
		const FNoolithLoadTimer Timer(TEXT("scripts: the actor's object (SpawnObject)"));
		bActorSpawned = Scripts->SpawnObject(0, TEXT("actor"), TEXT("actor"), Position, Direction);
	}
	if (bProfile)
	{
		ReportScriptProfile(*Scripts, TEXT("newgame_") + LevelName);
	}
	bALife = CVarALife.GetValueOnGameThread() != 0 && Scripts->HasALife();
	UE_LOG(LogNoolith, Log, TEXT("Scripts: %s"), *Describe());
}

FString UNoolithScriptSubsystem::Describe() const
{
	FNoolithScriptEngine* Scripts = GetEngine();
	if (!Scripts)
	{
		return TEXT("not running here (no level built since the scripts started, or noolith.Scripts 0)");
	}
	FString Text = Level + TEXT(": ");
	if (!bActorSpawned)
	{
		Text += TEXT("no actor");
	}
	else if (Scripts->IsObjectRunning(0))
	{
		Text += TEXT("the actor's script is running");
	}
	else
	{
		Text += TEXT("the actor's script stopped on an error (in the log above)");
	}
	if (bALife)
	{
		Text += FString::Printf(TEXT("; A-Life: %d people and monsters on the level"), ALifeModels.Num());
	}
	const int32 Missing = Scripts->GetMissingApi().Num();
	if (Missing > 0)
	{
		Text += FString::Printf(TEXT("; %d engine functions it used aren't ported yet (noolith.ScriptReport)"), Missing);
	}
	return Text;
}

void UNoolithScriptSubsystem::Tick(float DeltaTime)
{
	FNoolithScriptEngine* Scripts = GetEngine();
	if (!Scripts)
	{
		return;
	}
	// noolith.ScriptProfileNow: only the scripts' own time counts, not the rest of the frame.
	Scripts->DropProfileGap();
	// The game's clock: this world's DeltaTime (dilated; no ticks while paused).
	Scripts->Advance(DeltaTime);
	if (bActorSpawned)
	{
		FVector Position, Direction;
		GetPlayer(Position, Direction);
		Scripts->UpdateObject(0, Position, Direction);
	}
	// The simulation around the actor (where UpdateObject just put it). Models are made a few a
	// frame (a squad's members, or a whole camp at the start, would hold up one frame otherwise).
	if (bALife)
	{
		Scripts->UpdateALife();
		PendingALife.Append(Scripts->TakeALifeSwitches());
		int32 Made = 0, Done = 0;
		for (; Done < PendingALife.Num(); ++Done)
		{
			if (PendingALife[Done].bOnline && Made++ >= 4)
			{
				break;
			}
			ApplyALifeSwitch(PendingALife[Done]);
		}
		PendingALife.RemoveAt(0, Done, EAllowShrinking::No);

		// Where they've walked to, and walking or standing as they go.
		for (const FNoolithCreaturePose& Pose : Scripts->GetCreaturePoses())
		{
			const TWeakObjectPtr<ANoolithAnimatedModel>* Found = ALifeModels.Find(Pose.Id);
			ANoolithAnimatedModel* Model = Found ? Found->Get() : nullptr;
			if (!Model)
			{
				continue;
			}
			Model->SetActorLocationAndRotation(Pose.Position, FRotator(0.0f, Pose.Yaw, 0.0f), false, nullptr, ETeleportType::TeleportPhysics);
			uint8& Playing = ALifeMovement.FindOrAdd(Pose.Id, 0);
			if (Playing != Pose.Movement)
			{
				Playing = Pose.Movement;
				if (Pose.Movement == 0 || !Model->PlayMove(Pose.Movement == 2))
				{
					Model->PlayIdle();
				}
			}
		}
	}
}

uint16 UNoolithScriptSubsystem::PersonInView(const FVector& Eye, const FVector& Direction, float Reach) const
{
	uint16 Best = 0xFFFF;
	double BestDot = 0.9; // within about 25 degrees of the view's line
	for (const TPair<uint16, TWeakObjectPtr<ANoolithAnimatedModel>>& Pair : ALifeModels)
	{
		const ANoolithAnimatedModel* Model = Pair.Value.Get();
		if (!Model)
		{
			continue;
		}
		// The model stands on its position: its chest is about 1.1 m up. A body lies there: it is
		// looked at near the ground.
		for (const double Height : {110.0, 20.0})
		{
			const FVector To = Model->GetActorLocation() + FVector(0.0, 0.0, Height) - Eye;
			const double Distance = To.Size();
			if (Distance > Reach + 60.0 || Distance < UE_KINDA_SMALL_NUMBER)
			{
				continue;
			}
			const double Dot = FVector::DotProduct(To / Distance, Direction);
			if (Dot > BestDot)
			{
				BestDot = Dot;
				Best = Pair.Key;
			}
		}
	}
	return Best;
}

void UNoolithScriptSubsystem::ApplyALifeSwitch(const FNoolithALifeSwitch& Switch)
{
	if (!Switch.bOnline)
	{
		ALifeMovement.Remove(Switch.Id);
		TWeakObjectPtr<ANoolithAnimatedModel> Model;
		if (ALifeModels.RemoveAndCopyValue(Switch.Id, Model) && Model.IsValid())
		{
			Model->Destroy();
		}
		return;
	}
	UWorld* World = GetWorld();
	UNoolithSkeletalSubsystem* Skeletal = UNoolithSkeletalSubsystem::Get(World);
	if (ALifeModels.Contains(Switch.Id) || !World || !Skeletal)
	{
		return;
	}
	if (Switch.Visual.IsEmpty() || !Skeletal->IsAnimated(Switch.Visual))
	{
		UE_LOG(LogNoolith, Verbose, TEXT("Noolith: %s: no animated model %s"), *Switch.Name, *Switch.Visual);
		return;
	}
	// On the floor under the spot (on the AI's graph, on the ground already: a metre up at most);
	// from then on where it walks to comes with the poses (the simulation spreads a squad out).
	FVector At = Switch.Position;
	if (UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(World))
	{
		FNoolithSurfaceHit Hit;
		if (Surfaces->FindSurface(At, 100.0f, 500.0f, Hit, ENoolithSurfaceSkip::Passable))
		{
			At.Z = Hit.GroundZ;
		}
	}
	FActorSpawnParameters Params;
	Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
	ANoolithAnimatedModel* Model = World->SpawnActor<ANoolithAnimatedModel>(ANoolithAnimatedModel::StaticClass(),
		FTransform(FRotator(0.0f, Switch.Yaw, 0.0f), At), Params);
	if (!Model)
	{
		return;
	}
	if (!Model->Setup(Switch.Visual))
	{
		Model->Destroy();
		return;
	}
#if WITH_EDITOR
	Model->SetActorLabel(Switch.Name);
#endif
	ALifeModels.Add(Switch.Id, Model);
	// Its condition from its spawn section; its death goes to the simulation.
	TSharedPtr<const FNoolithGameConfig> Config;
	if (UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World))
	{
		Config = FNoolithGameConfig::Get(Assets->GetGameDataDir());
	}
	UNoolithHealthComponent* Health = Config.IsValid() ? UNoolithHealthComponent::AddTo(Model, Switch.Section, Config->GetIni()) : nullptr;
	if (!Health)
	{
		return;
	}
	if (!Switch.bAlive)
	{
		Health->SetDead();
		return;
	}
	const TWeakObjectPtr<UNoolithScriptSubsystem> WeakThis(this);
	const uint16 Id = Switch.Id;
	Health->OnDied = [WeakThis, Id](uint32 Killer)
	{
		if (UNoolithScriptSubsystem* Self = WeakThis.Get())
		{
			if (FNoolithScriptEngine* Scripts = Self->GetEngine())
			{
				Scripts->ALifeObjectDied(Id, static_cast<uint16>(FMath::Min<uint32>(Killer, 0xFFFF)));
			}
		}
	};
}

void UNoolithScriptSubsystem::LevelUnloading()
{
	Stop();
}

void UNoolithScriptSubsystem::Stop()
{
	using namespace NoolithScriptingDetail;
	if (FNoolithScriptEngine* Scripts = GetEngine())
	{
		if (bActorSpawned)
		{
			Scripts->DestroyObject(0);
		}
		Scripts->TimeOfDay = nullptr;
		Scripts->Camera = nullptr;
		Scripts->WeatherHandler = nullptr;
		Scripts->WeatherNameGetter = nullptr;
		Scripts->InputHandler = nullptr;
		Scripts->PostEffectHandler = nullptr;
		Scripts->Effects.Reset();
	}
	SetPlayerInput(true);
	bActorSpawned = false;
	bALife = false;
	// The simulation's people and monsters go with its game.
	const UWorld* World = GetWorld();
	if (World && !World->bIsTearingDown)
	{
		for (const TPair<uint16, TWeakObjectPtr<ANoolithAnimatedModel>>& Pair : ALifeModels)
		{
			if (Pair.Value.IsValid())
			{
				Pair.Value->Destroy();
			}
		}
	}
	ALifeModels.Reset();
	ALifeMovement.Reset();
	PendingALife.Reset();
	EngineGeneration = 0;
	if (GameOwner.Get() == this)
	{
		GameOwner.Reset();
	}
}

void UNoolithScriptSubsystem::SetPlayerInput(bool bEnabled)
{
	if (bInputDisabled == !bEnabled)
	{
		return;
	}
	bInputDisabled = !bEnabled;
	const UWorld* World = GetWorld();
	APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
	if (!PC)
	{
		return;
	}
	// Counted flags: one step each way, so this never fights the controller's other users.
	PC->SetIgnoreMoveInput(bInputDisabled);
	PC->SetIgnoreLookInput(bInputDisabled);
	UE_LOG(LogNoolith, Log, TEXT("Scripts: the player's input %s"), bInputDisabled ? TEXT("off (level.disable_input)") : TEXT("on"));
}

void UNoolithScriptSubsystem::Deinitialize()
{
	using namespace NoolithScriptingDetail;
	// The engine goes with the world, whoever made it (a game here, the console's noolith.Lua): the
	// next Play starts the scripts again. Only a game another world still runs keeps it.
	Stop();
	const bool bOtherWorldRuns = GameOwner.IsValid() && GameOwner.Get() != this && GameOwner->GetEngine();
	if (!bOtherWorldRuns)
	{
		NoolithResetScripts();
	}
	Super::Deinitialize();
}

static FAutoConsoleCommandWithWorldArgsAndOutputDevice GNoolithLua(
	TEXT("noolith.Lua"),
	TEXT("Runs Lua in the game's script engine, e.g. noolith.Lua print(_VERSION) or noolith.Lua 2 ^ 10"),
	FConsoleCommandWithWorldArgsAndOutputDeviceDelegate::CreateLambda(
		[](const TArray<FString>& Args, UWorld* World, FOutputDevice& Ar)
		{
			FNoolithScriptEngine* Scripts = NoolithScriptingDetail::ForWorld(World, Ar);
			if (!Scripts || Args.Num() == 0)
			{
				return;
			}
			Scripts->PrintHandler = [&Ar](const FString& Line) { Ar.Log(Line); };
			FString Error;
			TArray<FString> Results;
			if (Scripts->RunString(FString::Join(Args, TEXT(" ")), Error, &Results))
			{
				if (Results.Num() > 0)
				{
					Ar.Log(FString::Join(Results, TEXT("\t")));
				}
			}
			else
			{
				Ar.Log(Error);
			}
			Scripts->PrintHandler = &NoolithScriptingDetail::ScriptPrint;
		}));

static FAutoConsoleCommandWithWorldArgsAndOutputDevice GNoolithCheckScripts(
	TEXT("noolith.CheckScripts"),
	TEXT("Compiles every script of the game and lists the ones with errors. noolith.CheckScripts run: also runs each script's top level (starting their state again)"),
	FConsoleCommandWithWorldArgsAndOutputDeviceDelegate::CreateLambda(
		[](const TArray<FString>& Args, UWorld* World, FOutputDevice& Ar)
		{
			FNoolithScriptEngine* Scripts = NoolithScriptingDetail::ForWorld(World, Ar);
			if (!Scripts)
			{
				return;
			}
			const bool bRun = Args.Num() > 0 && Args[0].Equals(TEXT("run"), ESearchCase::IgnoreCase);
			const TArray<FString> Names = Scripts->GetScriptNames();
			int32 Failed = 0;
			for (const FString& Name : Names)
			{
				FString Error;
				if (!(bRun ? Scripts->RunScript(Name, Error) : Scripts->CompileScript(Name, Error)))
				{
					Ar.Log(Error);
					++Failed;
				}
			}
			if (Names.Num() == 0)
			{
				Ar.Logf(TEXT("No scripts in %s\\scripts (convert the game first)."), *Scripts->GetDataDir());
			}
			else
			{
				Ar.Logf(TEXT("%d scripts %s, %d with errors."), Names.Num(), bRun ? TEXT("run") : TEXT("compiled"), Failed);
			}
		}));

static FAutoConsoleCommandWithWorldAndArgs GNoolithScriptReport(
	TEXT("noolith.ScriptReport"),
	TEXT("The game's scripts: what runs, and the engine functions they used that aren't ported yet"),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda(
		[](const TArray<FString>& Args, UWorld* World)
		{
			const UNoolithScriptSubsystem* Subsystem = UNoolithScriptSubsystem::Get(World);
			UE_LOG(LogNoolith, Display, TEXT("Scripts: %s"), Subsystem ? *Subsystem->Describe() : TEXT("no game running (start Play first)"));
			if (const FNoolithScriptEngine* Scripts = NoolithScriptingDetail::Engine.Get())
			{
				const TArray<FString> Missing = Scripts->GetMissingApi();
				if (Missing.Num() > 0)
				{
					UE_LOG(LogNoolith, Display, TEXT("Not ported yet, in the order the scripts first used them (%d): %s"), Missing.Num(),
						*FString::Join(Missing, TEXT(", ")));
				}
			}
		}));

static FAutoConsoleCommandWithWorldAndArgs GNoolithScriptProfileNow(
	TEXT("noolith.ScriptProfileNow"),
	TEXT("noolith.ScriptProfileNow [seconds=10] - profile the game's scripts while playing for that long, then list where their time went ")
	TEXT("(and the call stacks in Saved/Profiling/Noolith). noolith.ScriptProfile 1 profiles their start of a game instead."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda(
		[](const TArray<FString>& Args, UWorld* World)
		{
			const UNoolithScriptSubsystem* Subsystem = UNoolithScriptSubsystem::Get(World);
			FNoolithScriptEngine* Scripts = Subsystem ? Subsystem->GetEngine() : nullptr;
			if (!Scripts)
			{
				UE_LOG(LogNoolith, Display, TEXT("Script profile: no game running (start Play and load a level)"));
				return;
			}
			if (Scripts->IsProfiling())
			{
				UE_LOG(LogNoolith, Display, TEXT("Script profile: one is already running"));
				return;
			}
			const float Seconds = Args.Num() > 0 ? FMath::Max(1.0f, FCString::Atof(*Args[0])) : 10.0f;
			Scripts->StartProfile();
			UE_LOG(LogNoolith, Display, TEXT("Script profile: %.0f s of play"), Seconds);
			FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda([Seconds, StartFrame = GFrameCounter](float) -> bool
			{
				// The engine the profile started on, if it's still there (ResetScripts makes a new one).
				if (FNoolithScriptEngine* Running = NoolithScriptingDetail::Engine.Get(); Running && Running->IsProfiling())
				{
					NoolithScriptingDetail::ReportScriptProfile(*Running, TEXT("play"), Seconds, GFrameCounter - StartFrame);
				}
				return false;
			}), Seconds);
		}));

static FAutoConsoleCommandWithWorldAndArgs GNoolithALifeReport(
	TEXT("noolith.ALifeReport"),
	TEXT("The game's A-Life simulation: its objects, squads, the people and monsters online, where the actor is"),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda(
		[](const TArray<FString>& Args, UWorld* World)
		{
			const UNoolithScriptSubsystem* Subsystem = UNoolithScriptSubsystem::Get(World);
			const FNoolithScriptEngine* Scripts = Subsystem ? Subsystem->GetEngine() : nullptr;
			if (!Scripts)
			{
				UE_LOG(LogNoolith, Display, TEXT("A-Life: no game running (start Play and load a level)"));
				return;
			}
			UE_LOG(LogNoolith, Display, TEXT("A-Life: %s; %d shown on the level"), *Scripts->DescribeALife(), Subsystem->NumALifeOnline());
		}));

static FAutoConsoleCommand GNoolithResetScripts(
	TEXT("noolith.ResetScripts"),
	TEXT("Starts the script engine again, so every script is loaded again (the next level built starts a game on it)"),
	FConsoleCommandDelegate::CreateLambda([]() { NoolithResetScripts(); }));

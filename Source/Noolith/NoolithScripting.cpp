#include "NoolithScripting.h"

#include "Camera/PlayerCameraManager.h"
#include "Components/CapsuleComponent.h"
#include "Engine/World.h"
#include "GameFramework/Character.h"
#include "GameFramework/PlayerController.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "HAL/PlatformTime.h"
#include "Misc/Paths.h"
#include "Noolith.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithEnvironment.h"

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
		if (Engine->GetState())
		{
			const double StartTime = FPlatformTime::Seconds();
			const bool bOk = Engine->Start();
			UE_LOG(LogNoolithScript, Verbose, TEXT("Script engine started in %.2f s%s."), FPlatformTime::Seconds() - StartTime,
				bOk ? TEXT("") : TEXT(", with errors"));
		}
	}
	return Engine->GetState() ? Engine.Get() : nullptr;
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
	FNoolithScriptEngine* Scripts = Acquire(true);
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
	// Post-process effectors (anims\*.ppe) aren't played yet: what the scripts ask for is logged.
	Scripts->PostEffectHandler = [](int32 Id, const FString& File, bool bLoop)
	{
		if (File.IsEmpty())
		{
			UE_LOG(LogNoolith, Log, TEXT("Scripts: post-process effector %d off"), Id);
		}
		else
		{
			UE_LOG(LogNoolith, Log, TEXT("Scripts: post-process effector %d %s%s (not drawn yet)"), Id, *File, bLoop ? TEXT(" looped") : TEXT(""));
		}
	};
	Scripts->SetLevelName(LevelName);

	FString Error;
	if (!Scripts->StartGame(Error))
	{
		UE_LOG(LogNoolithScript, Error, TEXT("The scripts' start of a game: %s"), *Error);
	}

	FVector Position, Direction;
	GetPlayer(Position, Direction);
	Actor = Scripts->SpawnObject(0, TEXT("actor"), TEXT("actor"), Position, Direction);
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
	if (!Actor)
	{
		Text += TEXT("no actor");
	}
	else if (Scripts->IsObjectRunning(Actor))
	{
		Text += TEXT("the actor's script is running");
	}
	else
	{
		Text += TEXT("the actor's script stopped on an error (in the log above)");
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
	// The game's clock: this world's DeltaTime (dilated; no ticks while paused).
	Scripts->Advance(DeltaTime);
	if (Actor)
	{
		FVector Position, Direction;
		GetPlayer(Position, Direction);
		Scripts->UpdateObject(Actor, Position, Direction);
	}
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
		if (Actor)
		{
			Scripts->DestroyObject(Actor);
		}
		Scripts->TimeOfDay = nullptr;
		Scripts->Camera = nullptr;
		Scripts->WeatherHandler = nullptr;
		Scripts->WeatherNameGetter = nullptr;
		Scripts->InputHandler = nullptr;
		Scripts->PostEffectHandler = nullptr;
	}
	SetPlayerInput(true);
	Actor = nullptr;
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

static FAutoConsoleCommandWithWorldAndArgs GNoolithALife(
	TEXT("noolith.ALife"),
	TEXT("The A-Life simulator's server objects: counts by class and what didn't decode; noolith.ALife <id or name> for one object"),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda(
		[](const TArray<FString>& Args, UWorld*)
		{
			const FNoolithScriptEngine* Scripts = NoolithScriptingDetail::Engine.Get();
			if (!Scripts || !Scripts->HasStartedGame())
			{
				UE_LOG(LogNoolith, Display, TEXT("A-Life: no game running (start Play first)"));
				return;
			}
			if (Args.Num() > 0)
			{
				const FString Text = Scripts->DescribeALifeObject(FString::Join(Args, TEXT(" ")));
				UE_LOG(LogNoolith, Display, TEXT("A-Life: %s"), Text.IsEmpty() ? TEXT("no such object") : *Text);
				return;
			}
			TArray<FString> Lines;
			Scripts->GetALifeReport().ParseIntoArrayLines(Lines);
			for (const FString& Line : Lines)
			{
				UE_LOG(LogNoolith, Display, TEXT("%s"), *Line);
			}
		}));

static FAutoConsoleCommand GNoolithResetScripts(
	TEXT("noolith.ResetScripts"),
	TEXT("Starts the script engine again, so every script is loaded again (the next level built starts a game on it)"),
	FConsoleCommandDelegate::CreateLambda([]() { NoolithResetScripts(); }));

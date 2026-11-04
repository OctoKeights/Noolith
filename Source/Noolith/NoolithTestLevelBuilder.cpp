// Editor-only: creates Noolith's test map (Noolith's own content, not game data).
//
// Run once in the editor console:  noolith.CreateTestLevel
// It creates /Game/Noolith/Maps/L_NoolithTest (levels are played in it; the main menu opens it) with a sun, sky, fog, a player start and a
// Noolith Test Bootstrap, which converts/loads the game data when Play is pressed. The world
// settings use ANoolithGameMode. Creates the base materials first if they don't exist yet.

#if WITH_EDITOR

#include "Noolith.h"
#include "NoolithGameMode.h"
#include "NoolithTestBootstrap.h"
#include "NoolithMenuGameMode.h"

#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "FileHelpers.h" // UEditorLoadingAndSavingUtils
#include "Engine/DirectionalLight.h"
#include "Engine/Engine.h"
#include "Engine/ExponentialHeightFog.h"
#include "Engine/SkyLight.h"
#include "Engine/World.h"
#include "GameFramework/PlayerStart.h"
#include "GameFramework/WorldSettings.h"
#include "GameMapsSettings.h"
#include "HAL/IConsoleManager.h"
#include "Misc/PackageName.h"
#include "UObject/UnrealType.h"

namespace NoolithTestLevelBuilder
{
	static const TCHAR* MapPath = TEXT("/Game/Noolith/Maps/L_NoolithTest");

	static void Create()
	{
		if (!FPackageName::DoesPackageExist(TEXT("/Game/Noolith/Materials/M_NoolithOpaque")))
		{
			GEngine->Exec(nullptr, TEXT("noolith.CreateBaseMaterials"));
		}

		// Asks to save the currently open map first.
		UWorld* World = UEditorLoadingAndSavingUtils::NewBlankMap(true);
		if (!World)
		{
			UE_LOG(LogNoolith, Error, TEXT("noolith.CreateTestLevel: couldn't create a new map."));
			return;
		}

		World->GetWorldSettings()->DefaultGameMode = ANoolithGameMode::StaticClass();

		ADirectionalLight* Sun = World->SpawnActor<ADirectionalLight>(FVector(0, 0, 1000), FRotator(-40.0f, 30.0f, 0.0f));
		Sun->GetRootComponent()->SetMobility(EComponentMobility::Movable);
		Sun->SetActorLabel(TEXT("Sun"));

		World->SpawnActor<ASkyAtmosphere>(FVector::ZeroVector, FRotator::ZeroRotator)->SetActorLabel(TEXT("SkyAtmosphere"));

		ASkyLight* Sky = World->SpawnActor<ASkyLight>(FVector(0, 0, 500), FRotator::ZeroRotator);
		Sky->GetRootComponent()->SetMobility(EComponentMobility::Movable);
		// Real-time capture so the sky light follows the sky atmosphere (set by name: the property
		// isn't public in every engine version).
		if (FBoolProperty* RealTime = FindFProperty<FBoolProperty>(USkyLightComponent::StaticClass(), TEXT("bRealTimeCapture")))
		{
			RealTime->SetPropertyValue_InContainer(Sky->GetLightComponent(), true);
		}
		Sky->SetActorLabel(TEXT("SkyLight"));

		World->SpawnActor<AExponentialHeightFog>(FVector::ZeroVector, FRotator::ZeroRotator)->SetActorLabel(TEXT("HeightFog"));

		// The player hovers until the level has loaded under it (ANoolithCharacter).
		World->SpawnActor<APlayerStart>(FVector(0, 0, 200), FRotator::ZeroRotator)->SetActorLabel(TEXT("PlayerStart"));

		World->SpawnActor<ANoolithTestBootstrap>(FVector(0, 0, 100), FRotator::ZeroRotator)->SetActorLabel(TEXT("NoolithTestBootstrap"));

		if (UEditorLoadingAndSavingUtils::SaveMap(World, MapPath))
		{
			UE_LOG(LogNoolith, Display, TEXT("Noolith test map saved as %s. Press Play to load the game data; change what loads on NoolithTestBootstrap."), MapPath);
		}
		else
		{
			UE_LOG(LogNoolith, Error, TEXT("noolith.CreateTestLevel: couldn't save %s."), MapPath);
		}
	}
}

namespace NoolithMenuLevelBuilder
{
	static const TCHAR* MenuMap = TEXT("/Game/Noolith/Maps/L_NoolithMenu");

	/** Sets a FSoftObjectPath property of the maps settings by name (they aren't all public). */
	static void SetMapSetting(UGameMapsSettings* Settings, const TCHAR* Property, const FString& Map)
	{
		if (FStructProperty* Prop = FindFProperty<FStructProperty>(UGameMapsSettings::StaticClass(), Property))
		{
			if (FSoftObjectPath* Path = Prop->ContainerPtrToValuePtr<FSoftObjectPath>(Settings))
			{
				*Path = FSoftObjectPath(Map);
			}
		}
	}

	/** Makes the main menu the map the editor opens and the game starts with (Project Settings > Maps & Modes). */
	static void MakeDefault()
	{
		UGameMapsSettings* Settings = GetMutableDefault<UGameMapsSettings>();
		const FString Map = FString(MenuMap) + TEXT(".") + FPackageName::GetShortName(MenuMap);
		SetMapSetting(Settings, TEXT("EditorStartupMap"), Map);
		SetMapSetting(Settings, TEXT("GameDefaultMap"), Map);
		Settings->TryUpdateDefaultConfigFile();
		UE_LOG(LogNoolith, Display, TEXT("Noolith: the main menu is now the editor startup map and the game default map."));
	}

	static void Create()
	{
		UWorld* World = UEditorLoadingAndSavingUtils::NewBlankMap(true);
		if (!World)
		{
			UE_LOG(LogNoolith, Error, TEXT("noolith.CreateMenuLevel: couldn't create a new map."));
			return;
		}
		World->GetWorldSettings()->DefaultGameMode = ANoolithMenuGameMode::StaticClass();
		World->SpawnActor<APlayerStart>(FVector::ZeroVector, FRotator::ZeroRotator)->SetActorLabel(TEXT("PlayerStart"));
		if (!UEditorLoadingAndSavingUtils::SaveMap(World, MenuMap))
		{
			UE_LOG(LogNoolith, Error, TEXT("noolith.CreateMenuLevel: couldn't save %s."), MenuMap);
			return;
		}
		UE_LOG(LogNoolith, Display, TEXT("Noolith main menu map saved as %s."), MenuMap);
		MakeDefault();
	}
}

static FAutoConsoleCommand GNoolithCreateMenuLevel(
	TEXT("noolith.CreateMenuLevel"),
	TEXT("Editor only: create (or overwrite) the main menu map /Game/Noolith/Maps/L_NoolithMenu and make it the startup and default map."),
	FConsoleCommandDelegate::CreateStatic(&NoolithMenuLevelBuilder::Create));

static FAutoConsoleCommand GNoolithCreateTestLevel(
	TEXT("noolith.CreateTestLevel"),
	TEXT("Editor only: create (or overwrite) the test map /Game/Noolith/Maps/L_NoolithTest, which loads converted game data on Play."),
	FConsoleCommandDelegate::CreateStatic(&NoolithTestLevelBuilder::Create));

#endif // WITH_EDITOR

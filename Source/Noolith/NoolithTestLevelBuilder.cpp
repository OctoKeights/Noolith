// Editor-only: creates Noolith's test map (Noolith's own content, not game data).
//
// Run once in the editor console:  noolith.CreateTestLevel
// It creates /Game/Noolith/Maps/L_NoolithTest with a sun, sky, fog, a player start and a
// Noolith Test Bootstrap, which converts/loads the game data when Play is pressed. The world
// settings use ANoolithGameMode. Creates the base materials first if they don't exist yet.

#if WITH_EDITOR

#include "Noolith.h"
#include "NoolithGameMode.h"
#include "NoolithTestBootstrap.h"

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

		// The default pawn flies, so nothing is needed underfoot while the level loads.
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

static FAutoConsoleCommand GNoolithCreateTestLevel(
	TEXT("noolith.CreateTestLevel"),
	TEXT("Editor only: create (or overwrite) the test map /Game/Noolith/Maps/L_NoolithTest, which loads converted game data on Play."),
	FConsoleCommandDelegate::CreateStatic(&NoolithTestLevelBuilder::Create));

#endif // WITH_EDITOR

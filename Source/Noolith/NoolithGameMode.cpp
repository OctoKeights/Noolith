#include "NoolithGameMode.h"
#include "NoolithLog.h"
#include "NoolithCharacter.h"
#include "NoolithDebugHUD.h"
#include "NoolithSettings.h"

ANoolithGameMode::ANoolithGameMode()
{
	HUDClass = ANoolithDebugHUD::StaticClass();
	DefaultPawnClass = ANoolithCharacter::StaticClass();
}

void ANoolithGameMode::InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage)
{
	Super::InitGame(MapName, Options, ErrorMessage);
	FNoolithSettings::Load();
}

void ANoolithGameMode::StartPlay()
{
	Super::StartPlay();
	UE_LOG(LogNoolith, Log, TEXT("Noolith: game mode started."));
}

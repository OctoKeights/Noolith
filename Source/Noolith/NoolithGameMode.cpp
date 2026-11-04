#include "NoolithGameMode.h"
#include "Noolith.h"
#include "NoolithCharacter.h"
#include "NoolithDebugHUD.h"

ANoolithGameMode::ANoolithGameMode()
{
	HUDClass = ANoolithDebugHUD::StaticClass();
	DefaultPawnClass = ANoolithCharacter::StaticClass();
}

void ANoolithGameMode::StartPlay()
{
	Super::StartPlay();
	UE_LOG(LogNoolith, Log, TEXT("Noolith: game mode started."));
}

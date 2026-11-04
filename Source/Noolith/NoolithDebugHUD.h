#pragma once

#include "CoreMinimal.h"
#include "GameFramework/HUD.h"
#include "NoolithDebugHUD.generated.h"

class UTexture;
class FNoolithLevelMenu;

/** Development HUD: the level picker (FNoolithLevelMenu) and converted textures on screen (noolith.ShowTexture). */
UCLASS()
class NOOLITH_API ANoolithDebugHUD : public AHUD
{
	GENERATED_BODY()

public:
	/** Pass nullptr to hide. */
	void ShowTexture(UTexture* Texture, const FString& Label, bool bUseAlpha);

	virtual void BeginPlay() override;
	virtual void EndPlay(const EEndPlayReason::Type EndPlayReason) override;
	virtual void DrawHUD() override;

private:
	UPROPERTY(Transient)
	TObjectPtr<UTexture> ShownTexture;

	FString ShownLabel;
	bool bShowAlpha = false;

	TSharedPtr<FNoolithLevelMenu> LevelMenu;
};

#pragma once

#include "CoreMinimal.h"
#include "GameFramework/HUD.h"
#include "NoolithDebugHUD.generated.h"

class UTexture;

/** Development HUD: shows a converted texture on screen (see noolith.ShowTexture). */
UCLASS()
class NOOLITH_API ANoolithDebugHUD : public AHUD
{
	GENERATED_BODY()

public:
	/** Pass nullptr to hide. */
	void ShowTexture(UTexture* Texture, const FString& Label, bool bUseAlpha);

	virtual void DrawHUD() override;

private:
	UPROPERTY(Transient)
	TObjectPtr<UTexture> ShownTexture;

	FString ShownLabel;
	bool bShowAlpha = false;
};

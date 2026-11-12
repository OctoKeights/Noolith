#pragma once

#include "CoreMinimal.h"
#include "Subsystems/WorldSubsystem.h"
#include "NoolithLoadingScreen.generated.h"

class SNoolithLoadingScreen;

/**
 * The loading screen: covers the view while a level is being built (and while the game is being
 * converted first), so the player sees a title, the stage and a progress bar instead of the level
 * appearing piece by piece. Shown from the level map's start until the player is placed in the
 * built level (ANoolithCharacter::IsWaitingForLevel), then fades out.
 *
 * The text and bar come from FNoolithProgress (the same numbers as the Output Log and the editor's
 * progress indicator). noolith.LoadingScreen 0 turns it off.
 */
UCLASS()
class NOOLITH_API UNoolithLoadingScreenSubsystem : public UTickableWorldSubsystem
{
	GENERATED_BODY()

public:
	virtual void Tick(float DeltaTime) override;
	virtual TStatId GetStatId() const override;
	/** The fade-out finishes under the game's menu too, which pauses the game (Escape during the fade). */
	virtual bool IsTickableWhenPaused() const override { return true; }
	virtual bool DoesSupportWorldType(const EWorldType::Type WorldType) const override;
	virtual void Deinitialize() override;

	/** True while the screen covers the view (on, and the player is waiting for a level). */
	bool ShouldShow() const;

private:
	void Show();
	void Hide();

	TSharedPtr<SNoolithLoadingScreen> Screen;
	float Opacity = 0.0f; // fades out once the level is ready
};

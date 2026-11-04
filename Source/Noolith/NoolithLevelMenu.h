#pragma once

#include "CoreMinimal.h"

class APlayerController;
class UGameViewportClient;
class SWidget;
template <typename OptionType> class SComboBox;

/**
 * Level picker in the top-right corner while playing: one dropdown of every converted level of every
 * converted game ("soc_original / l01_escape", "cop_original / zaton"). Choosing one runs
 * noolith.LoadLevel <game> <level>. Installed games that aren't converted yet are listed too; picking
 * one converts it in the background. In the editor, Shift+F1 frees the mouse to use it.
 * Shown by ANoolithDebugHUD; noolith.LevelMenu 0 hides it.
 */
class NOOLITH_API FNoolithLevelMenu : public TSharedFromThis<FNoolithLevelMenu>
{
public:
	void Show(APlayerController* Owner);
	void Hide();

private:
	void Refresh();
	void OnPicked(TSharedPtr<FString> Item);
	FText CurrentLabel() const;

	TWeakObjectPtr<APlayerController> Owner;
	TWeakObjectPtr<UGameViewportClient> Viewport;
	TSharedPtr<SWidget> Root;
	TSharedPtr<SComboBox<TSharedPtr<FString>>> Combo;
	TArray<TSharedPtr<FString>> Options;
};

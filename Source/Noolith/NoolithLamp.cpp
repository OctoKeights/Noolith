#include "NoolithLamp.h"
#include "Noolith.h"

#include "Components/PointLightComponent.h"
#include "Engine/Engine.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "HAL/IConsoleManager.h"

static TAutoConsoleVariable<float> CVarNoolithLampIntensity(
	TEXT("noolith.LampIntensity"),
	10.0f,
	TEXT("Unreal intensity of a lamp whose game colour is 1.0 (lamps use unitless intensity, like the game). ")
	TEXT("10 matches the test map's 10 lux sun, the way the game's lamps relate to its sun. Changes apply to lamps immediately."));

static TAutoConsoleVariable<int32> CVarNoolithLampShadows(
	TEXT("noolith.LampShadows"),
	1,
	TEXT("Lamps cast shadows, as in the game's DX9+ renderers (0 = off, cheaper with many lamps). Changes apply to lamps immediately."));

namespace
{
	/** Applies console changes to every lamp in every world. */
	void RefreshAllLamps(IConsoleVariable*)
	{
		if (!GEngine)
		{
			return;
		}
		for (const FWorldContext& Context : GEngine->GetWorldContexts())
		{
			if (UWorld* World = Context.World())
			{
				for (TActorIterator<ANoolithLamp> It(World); It; ++It)
				{
					It->Refresh();
				}
			}
		}
	}

	struct FRegisterLampCallbacks
	{
		FRegisterLampCallbacks()
		{
			CVarNoolithLampIntensity->SetOnChangedCallback(FConsoleVariableDelegate::CreateStatic(&RefreshAllLamps));
			CVarNoolithLampShadows->SetOnChangedCallback(FConsoleVariableDelegate::CreateStatic(&RefreshAllLamps));
		}
	} GRegisterLampCallbacks;
}

ANoolithLamp::ANoolithLamp()
{
	PrimaryActorTick.bCanEverTick = false;

	Light = CreateDefaultSubobject<UPointLightComponent>(TEXT("Light"));
	Light->SetMobility(EComponentMobility::Movable);
	Light->bUseInverseSquaredFalloff = false; // X-Ray: saturate(1 - d^2 / range^2)
	Light->LightFalloffExponent = 1.0f;
	Light->SpecularScale = 0.2f;              // X-Ray: specular = 0.2 * diffuse
	Light->SourceRadius = 0.0f;
	SetRootComponent(Light);
}

void ANoolithLamp::Setup(const FNoolithLampData& InData)
{
	Data = InData;
	SetActorLocation(Data.Position);
#if WITH_EDITOR
	SetActorLabel(FString::Printf(TEXT("Lamp_%d"), Data.Index));
#endif
	Refresh();
}

void ANoolithLamp::Refresh()
{
	if (!Light)
	{
		return;
	}
	const FLinearColor Color(FMath::Max(0.0f, Data.Color.R), FMath::Max(0.0f, Data.Color.G), FMath::Max(0.0f, Data.Color.B));
	const float Brightness = FMath::Max3(Color.R, Color.G, Color.B);

	// Unreal stores light colours as 8-bit, so brightness above 1 goes into the intensity.
	Light->SetLightColor(Brightness > KINDA_SMALL_NUMBER ? Color / Brightness : FLinearColor::Black);
	Light->SetIntensity(Brightness * BrightnessScale * CVarNoolithLampIntensity.GetValueOnGameThread());
	Light->SetAttenuationRadius(FMath::Max(1.0f, Data.Range));
	Light->SetCastShadows(CVarNoolithLampShadows.GetValueOnGameThread() != 0);
	Light->SetVisibility(bOn && Brightness > KINDA_SMALL_NUMBER);
}

void ANoolithLamp::SetLampOn(bool bInOn)
{
	bOn = bInOn;
	Refresh();
}

void ANoolithLamp::SetBrightnessScale(float Scale)
{
	BrightnessScale = FMath::Max(0.0f, Scale);
	Refresh();
}

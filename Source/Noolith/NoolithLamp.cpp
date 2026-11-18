#include "NoolithLamp.h"
#include "NoolithLog.h"

#include "Components/PointLightComponent.h"
#include "Engine/Engine.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "HAL/IConsoleManager.h"

static TAutoConsoleVariable<float> CVarNoolithLampIntensity(
	TEXT("noolith.LampIntensity"),
	5.0f,
	TEXT("Unreal intensity of a lamp whose game colour is 1.0 (lamps use unitless intensity, like the game). ")
	TEXT("Changes apply to lamps immediately."));

static TAutoConsoleVariable<int32> CVarNoolithLampShadows(
	TEXT("noolith.LampShadows"),
	1,
	TEXT("Lamps cast shadows, as in the game's DX9+ renderers (0 = off, cheaper with many lamps). Changes apply to lamps immediately."));

static TAutoConsoleVariable<float> CVarNoolithLampFade(
	TEXT("noolith.LampFade"),
	0.5f,
	TEXT("How far away lamps still light, as the game's r2_slight_fade (0.2 .. 1, default 0.5; bigger = farther): a lamp fades out ")
	TEXT("about 55 m x sqrt(range in m) away at the default. 0 = never. Changes apply to lamps immediately."));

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
			CVarNoolithLampIntensity.AsVariable()->SetOnChangedCallback(FConsoleVariableDelegate::CreateStatic(&RefreshAllLamps));
			CVarNoolithLampShadows.AsVariable()->SetOnChangedCallback(FConsoleVariableDelegate::CreateStatic(&RefreshAllLamps));
			CVarNoolithLampFade.AsVariable()->SetOnChangedCallback(FConsoleVariableDelegate::CreateStatic(&RefreshAllLamps));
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

	// Distance: X-Ray stops drawing a (shadowed) static light once it covers too little of the screen
	// (light::get_LOD, checked in r__dsgraph_build): ssa = r2_slight_fade * range / distance^2 against
	// r__ssa_glod_end (64) scaled by the screen, g_fSCREEN = width * height * (90 / fov)^2 * r__geometry_lod
	// (r2_R_calculate.cpp). Taken at 1920x1080, the game's 67.5 degree field of view and r__geometry_lod
	// 0.75. The game cuts the light off there; it fades out over the last fifth here instead.
	const float Fade = FMath::Clamp(CVarNoolithLampFade.GetValueOnGameThread(), 0.0f, 4.0f);
	float MaxDistance = 0.0f; // 0 = no limit
	if (Fade > 0.0f)
	{
		constexpr float ReferenceScreen = 1920.0f * 1080.0f * (90.0f / 67.5f) * (90.0f / 67.5f) * 0.75f;
		constexpr float SsaEnd = (64.0f / 3.0f) * (64.0f / 3.0f) / ReferenceScreen; // r_ssaGLOD_end
		const float RangeMetres = FMath::Max(0.01f, Data.Range / 100.0f);
		MaxDistance = FMath::Sqrt(Fade * RangeMetres / SsaEnd) * 100.0f;
	}
	if (Light->MaxDrawDistance != MaxDistance)
	{
		Light->MaxDrawDistance = MaxDistance;
		Light->MaxDistanceFadeRange = MaxDistance * 0.2f;
		Light->MarkRenderStateDirty(); // read when the light's render state is made
	}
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

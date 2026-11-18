#include "NoolithEnvironment.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithSettings.h"
#include "NoolithText.h"

#include "Components/DirectionalLightComponent.h"
#include "Components/ExponentialHeightFogComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "Engine/DirectionalLight.h"
#include "Engine/ExponentialHeightFog.h"
#include "Engine/PostProcessVolume.h"
#include "Engine/SkyLight.h"
#include "Engine/StaticMesh.h"
#include "Engine/StaticMeshActor.h"
#include "Engine/TextureCube.h"
#include "Components/StaticMeshComponent.h"
#include "Camera/PlayerCameraManager.h"
#include "GameFramework/PlayerController.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "Misc/Paths.h"
#include "UObject/UnrealType.h"

static TAutoConsoleVariable<int32> CVarNoolithEnvironment(
	TEXT("noolith.Environment"),
	1,
	TEXT("Drive the sun, sky light and fog from the game's day/night cycle and weather (0 = leave the map's lighting alone)."));

static TAutoConsoleVariable<float> CVarNoolithTimeFactor(
	TEXT("noolith.TimeFactor"),
	-1.0f,
	TEXT("Game time speed (game seconds per real second). -1 = the game's alife.ltx time_factor (10 in Call of Pripyat); 0 = stop the clock."));

static TAutoConsoleVariable<float> CVarNoolithSunIntensity(
	TEXT("noolith.SunIntensity"),
	10.0f,
	TEXT("Sun illuminance (lux) for a weather sun_color of 1.0."));

static TAutoConsoleVariable<float> CVarNoolithExposure(
	TEXT("noolith.Exposure"),
	-0.5f,
	TEXT("Exposure compensation in stops (EV) on top of Unreal's eye adaptation: below 0 darker, above 0 brighter."));

static TAutoConsoleVariable<float> CVarNoolithSkyIntensity(
	TEXT("noolith.SkyIntensity"),
	1.0f,
	TEXT("Sky light intensity for the game's hemisphere colour (X-Ray uses 2 x hemisphere_color as its sky ambient)."));

static TAutoConsoleVariable<int32> CVarNoolithGameSky(
	TEXT("noolith.GameSky"),
	1,
	TEXT("Draw the game's own sky (its cube maps, blended by the weather) instead of Unreal's sky atmosphere (0 = sky atmosphere)."));

static TAutoConsoleVariable<int32> CVarNoolithSkyAtmosphere(
	TEXT("noolith.SkyAtmosphere"),
	0,
	TEXT("Keep Unreal's sky atmosphere on together with the game's sky (1): its aerial perspective (distance haze) on the level and its light in the sky light. ")
	TEXT("0 = the game's sky replaces it, as in X-Ray."));

static TAutoConsoleVariable<int32> CVarNoolithSkyFog(
	TEXT("noolith.SkyFog"),
	0,
	TEXT("Let the height fog cover the game's sky too (1). 0 = the sky stays clear of fog, as in X-Ray."));

static TAutoConsoleVariable<int32> CVarNoolithWeatherFog(
	TEXT("noolith.WeatherFog"),
	1,
	TEXT("Drive the height fog from the weather (1). 0 = leave the fog as it's set up in the map (Unreal's own settings)."));

static TAutoConsoleVariable<float> CVarNoolithSkyDomeIntensity(
	TEXT("noolith.SkyDomeIntensity"),
	1.0f,
	TEXT("Brightness of the game's sky (multiplies the weather's sky_color)."));

static TAutoConsoleVariable<int32> CVarNoolithDynamicWeather(
	TEXT("noolith.DynamicWeather"),
	1,
	TEXT("Let the weather change by itself every game hour, by the game's dynamic weather chances (Call of Pripyat). 0 = keep the current weather."));

static TAutoConsoleVariable<int32> CVarNoolithClouds(
	TEXT("noolith.Clouds"),
	1,
	TEXT("Draw the game's moving cloud layer over its sky (0 = off)."));

static TAutoConsoleVariable<float> CVarNoolithFogScale(
	TEXT("noolith.FogScale"),
	0.25f,
	TEXT("Multiplier on the fog density derived from the weather's fog_distance/fog_density (0 = no weather fog)."));

namespace
{
	constexpr float DayLength = NOOLITH_WEATHER_DAY_LENGTH;

	FString GameName()
	{
		static IConsoleVariable* const Var = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.Game"));
		return Var ? Var->GetString() : FString();
	}

	/** The game's config folder ("configs" in Clear Sky and Call of Pripyat, "config" in Shadow of Chernobyl). */
	FString ConfigDir(const FString& DataDir)
	{
		for (const TCHAR* Name : {TEXT("configs"), TEXT("config")})
		{
			const FString Dir = FPaths::Combine(DataDir, Name);
			if (IFileManager::Get().DirectoryExists(*Dir))
			{
				return Dir;
			}
		}
		return FPaths::Combine(DataDir, TEXT("configs"));
	}

	void AddWeatherName(void* User, NoolithStr Name)
	{
		static_cast<TArray<FString>*>(User)->Add(NoolithToString(Name));
	}

	void AddAmbientChannel(void* User, const NoolithAmbientChannel* Source)
	{
		FNoolithAmbientChannel& Channel = static_cast<TArray<FNoolithAmbientChannel>*>(User)->AddDefaulted_GetRef();
		for (const NoolithStr& Sound : MakeArrayView(Source->sounds, static_cast<int32>(Source->sound_count)))
		{
			Channel.Sounds.Add(NoolithToString(Sound));
		}
		Channel.Distance = FVector2D(Source->min_distance, Source->max_distance);
		Channel.Period = FIntVector4(Source->period[0], Source->period[1], Source->period[2], Source->period[3]);
	}

	/** A light's brightness has moved by more than a quarter percent from what was sent (or nothing was). */
	bool IntensityChanged(float Sent, float Wanted)
	{
		return Sent < 0.0f || FMath::Abs(Wanted - Sent) > 0.0025f * FMath::Max(FMath::Abs(Sent), 1e-3f);
	}

	FLinearColor Normalised(const FLinearColor& C, float& OutBrightness)
	{
		const FLinearColor Clamped(FMath::Max(0.0f, C.R), FMath::Max(0.0f, C.G), FMath::Max(0.0f, C.B));
		OutBrightness = FMath::Max3(Clamped.R, Clamped.G, Clamped.B);
		return OutBrightness > KINDA_SMALL_NUMBER ? Clamped / OutBrightness : FLinearColor::White;
	}
}

UNoolithEnvironmentSubsystem* UNoolithEnvironmentSubsystem::Get(const UWorld* World)
{
	return World ? World->GetSubsystem<UNoolithEnvironmentSubsystem>() : nullptr;
}

bool UNoolithEnvironmentSubsystem::DoesSupportWorldType(const EWorldType::Type WorldType) const
{
	return WorldType == EWorldType::Game || WorldType == EWorldType::PIE;
}

TStatId UNoolithEnvironmentSubsystem::GetStatId() const
{
	RETURN_QUICK_DECLARE_CYCLE_STAT(UNoolithEnvironmentSubsystem, STATGROUP_Tickables);
}

void UNoolithEnvironmentSubsystem::OnWorldBeginPlay(UWorld& InWorld)
{
	Super::OnWorldBeginPlay(InWorld);
	bBegun = true;
}

float UNoolithEnvironmentSubsystem::GetTimeFactor() const
{
	const float Override = CVarNoolithTimeFactor.GetValueOnGameThread();
	return Override >= 0.0f ? Override : GameTimeFactor;
}

void UNoolithEnvironmentSubsystem::SetTimeOfDay(float Seconds)
{
	TimeOfDay = FMath::Fmod(FMath::Fmod(Seconds, DayLength) + DayLength, DayLength);
	// The clock jumped: the hours to blend are chosen again (as the game's forced weather change
	// on a time change does).
	noolith_weather_cycle_invalidate(Cycle.get());
	Apply();
}

FString UNoolithEnvironmentSubsystem::Describe() const
{
	const int32 Minutes = FMath::FloorToInt(TimeOfDay / 60.0f);
	return FString::Printf(TEXT("%02d:%02d (%s, x%g)"), Minutes / 60, Minutes % 60,
		WeatherName.IsEmpty() ? TEXT("no weather") : *WeatherName, GetTimeFactor());
}

const NoolithWeatherConfigs* UNoolithEnvironmentSubsystem::GetConfigs() const
{
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(GetWorld());
	if (!Assets)
	{
		return nullptr;
	}
	const FString Dir = ConfigDir(Assets->GetGameDataDir());
	if (!Configs || ConfigsDir != Dir)
	{
		ConfigsDir = Dir;
		const FNoolithUtf8 DirText(Dir);
		Configs.reset(noolith_weather_configs_new(DirText.Str()));
	}
	return Configs.get();
}

void UNoolithEnvironmentSubsystem::LoadGameSettings()
{
	LoadedGame = GameName();
	Cycle.reset(noolith_weather_cycle_new());
	WeatherName.Reset();
	bDynamicWeather = false;
	Configs.reset(); // read again: the game, or its converted data, may have changed

	const NoolithWeatherConfigs* Weathers = GetConfigs();
	if (!Weathers)
	{
		return;
	}

	// Game clock (alife.ltx): time_factor and start_time.
	NoolithGameClock Clock;
	if (noolith_weather_configs_clock(Weathers, &Clock))
	{
		GameTimeFactor = Clock.time_factor;
		TimeOfDay = Clock.start_time;
	}

	// Call of Pripyat's dynamic weather: [dynamic_default] state = chance; state "clear" is the
	// weather file default_clear.ltx, and so on.
	bDynamicWeather = noolith_weather_configs_has_dynamic(Weathers);

	// The game's default weather: "default" in Shadow of Chernobyl and Clear Sky, "default_clear"
	// in Call of Pripyat.
	for (const TCHAR* Name : {TEXT("default"), TEXT("default_clear"), TEXT("[default]")})
	{
		if (SetWeather(Name))
		{
			return;
		}
	}
	const TArray<FString> Names = WeatherNames();
	if (Names.Num() == 0 || !SetWeather(Names[0]))
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: no weather found for %s. The map's lighting is left as it is."), *LoadedGame);
	}
}

TArray<FString> UNoolithEnvironmentSubsystem::WeatherNames() const
{
	TArray<FString> Names;
	if (const NoolithWeatherConfigs* Weathers = GetConfigs())
	{
		noolith_weather_configs_each_name(Weathers, &AddWeatherName, &Names);
	}
	return Names;
}

bool UNoolithEnvironmentSubsystem::SetWeather(const FString& InName)
{
	return ChangeWeather(InName, false);
}

bool UNoolithEnvironmentSubsystem::BlendToWeather(const FString& InName)
{
	return ChangeWeather(InName, true);
}

bool UNoolithEnvironmentSubsystem::SetScriptWeather(const FString& InName, bool bNow)
{
	if (!bScriptedWeather)
	{
		UE_LOG(LogNoolith, Display, TEXT("Noolith: the game's scripts set the weather from here on (%s)"), *InName);
		bScriptedWeather = true;
	}
	return ChangeWeather(InName, !bNow);
}

bool UNoolithEnvironmentSubsystem::ChangeWeather(const FString& InName, bool bSmooth)
{
	const NoolithWeatherConfigs* Weathers = GetConfigs();
	if (!Weathers || !Cycle)
	{
		return false;
	}
	const FString Name = InName.ToLower();
	const FNoolithUtf8 NameText(Name);
	// CEnvironment::SetWeather: forced (at once), or blending on from the hour being blended to
	// into the new weather's next one. False if it has no such weather (or no hours).
	size_t Keys = 0;
	if (!noolith_weather_cycle_set(Cycle.get(), Weathers, NameText.Str(), !bSmooth || Name == WeatherName, &Keys))
	{
		return false;
	}
	const int32 KeyCount = static_cast<int32>(Keys);
	WeatherName = Name;
	UE_LOG(LogNoolith, Display, TEXT("Noolith: weather %s (%d keys), %s"), *WeatherName, KeyCount, *Describe());
	Apply();
	return true;
}

UNoolithEnvironmentSubsystem::FUnrealWeather UNoolithEnvironmentSubsystem::ToUnreal(const NoolithWeatherMix& Mix)
{
	// X-Ray space (x right, y up, z forward) -> Unreal (X forward, Y right, Z up); metres -> cm.
	auto XrayDirection = [](const float D[3]) { return FVector(D[2], D[0], D[1]).GetSafeNormal(); };
	auto XrayColour = [](const float C[3]) { return FLinearColor(C[0], C[1], C[2]); };
	constexpr float CmPerMetre = 100.0f;

	FUnrealWeather W;
	W.SunColor = XrayColour(Mix.sun_color);
	W.SunDirection = XrayDirection(Mix.sun_dir);
	W.HemiColor = XrayColour(Mix.hemi_color);
	W.SkyColor = XrayColour(Mix.sky_color);
	W.FogColor = XrayColour(Mix.fog_color);
	W.FogNear = Mix.fog_near * CmPerMetre;
	W.FogFar = Mix.fog_far * CmPerMetre;
	W.SkyRotation = Mix.sky_rotation;
	W.CloudsColor = FLinearColor(Mix.clouds_color[0], Mix.clouds_color[1], Mix.clouds_color[2], Mix.clouds_color[3]);
	W.SkyTexture = NoolithToString(Mix.sky_texture[0]);
	W.SkyTextureB = NoolithToString(Mix.sky_texture[1]);
	W.CloudsTexture = NoolithToString(Mix.clouds_texture[0]);
	W.CloudsTextureB = NoolithToString(Mix.clouds_texture[1]);
	W.SkyBlend = Mix.blend;
	W.Ambient = NoolithToString(Mix.ambient);
	return W;
}

void UNoolithEnvironmentSubsystem::FindOrSpawnActors()
{
	UWorld* World = GetWorld();
	if (!World)
	{
		return;
	}
	if (!Sun.IsValid())
	{
		Pushed.SunIntensity = -1.0f; // another light: send everything again
		TActorIterator<ADirectionalLight> It(World);
		Sun = It ? *It : World->SpawnActor<ADirectionalLight>();
		if (Sun.IsValid())
		{
			Sun->GetRootComponent()->SetMobility(EComponentMobility::Movable);
			if (UDirectionalLightComponent* Light = Cast<UDirectionalLightComponent>(Sun->GetLightComponent()))
			{
				Light->SetAtmosphereSunLight(true);
			}
		}
		if (!TActorIterator<ASkyAtmosphere>(World))
		{
			World->SpawnActor<ASkyAtmosphere>();
		}
	}
	if (!Sky.IsValid())
	{
		Pushed.SkyIntensity = -1.0f;
		TActorIterator<ASkyLight> It(World);
		Sky = It ? *It : World->SpawnActor<ASkyLight>();
		if (Sky.IsValid() && !It)
		{
			Sky->GetRootComponent()->SetMobility(EComponentMobility::Movable);
			if (FBoolProperty* RealTime = FindFProperty<FBoolProperty>(USkyLightComponent::StaticClass(), TEXT("bRealTimeCapture")))
			{
				RealTime->SetPropertyValue_InContainer(Sky->GetLightComponent(), true);
			}
		}
	}
	if (!Fog.IsValid())
	{
		TActorIterator<AExponentialHeightFog> It(World);
		Fog = It ? *It : World->SpawnActor<AExponentialHeightFog>();
	}
	if (!PostProcess.IsValid())
	{
		// Our own, everywhere, below any the map has (whose settings win where they overlap).
		FActorSpawnParameters Params;
		Params.ObjectFlags |= RF_Transient;
		PostProcess = World->SpawnActor<APostProcessVolume>(Params);
		if (PostProcess.IsValid())
		{
			PostProcess->bUnbound = true;
			PostProcess->Priority = -100.0f;
		}
	}
}

void UNoolithEnvironmentSubsystem::SetScriptPostProcess(bool bActive, const FLinearColor& Base, const FLinearColor& Add, float Gray, float NoiseIntensity)
{
	if (!PostProcess.IsValid())
	{
		return;
	}
	// X-Ray's combine: the picture, greyed by Gray, x Base x 2, + Add.
	FPostProcessSettings& S = PostProcess->Settings;
	S.bOverride_ColorGain = bActive;
	S.bOverride_ColorSaturation = bActive;
	S.bOverride_ColorOffset = bActive;
	S.bOverride_FilmGrainIntensity = bActive;
	if (bActive)
	{
		S.ColorGain = FVector4(Base.R * 2.0f, Base.G * 2.0f, Base.B * 2.0f, 1.0f);
		const float Saturation = 1.0f - FMath::Clamp(Gray, 0.0f, 1.0f);
		S.ColorSaturation = FVector4(Saturation, Saturation, Saturation, 1.0f);
		S.ColorOffset = FVector4(Add.R, Add.G, Add.B, 0.0f);
		S.FilmGrainIntensity = FMath::Clamp(NoiseIntensity, 0.0f, 1.0f);
	}
}

void UNoolithEnvironmentSubsystem::Apply()
{
	NoolithWeatherMix Mix;
	if (!Cycle || !noolith_weather_cycle_has_weather(Cycle.get()) || CVarNoolithEnvironment.GetValueOnGameThread() == 0 ||
		!noolith_weather_cycle_evaluate(Cycle.get(), TimeOfDay, &Mix))
	{
		return;
	}
	FindOrSpawnActors();
	// The weather now, as X-Ray blends it (CEnvironment::lerp), in Unreal's units and space.
	const FUnrealWeather K = ToUnreal(Mix);

	// Sun: X-Ray's dynamic sun (or the weather's fixed sun_dir), colour faded near the horizon.
	if (Sun.IsValid())
	{
		float Brightness = 0.0f;
		const FLinearColor Tint = Normalised(K.SunColor, Brightness);
		// The light shines along its forward axis. Turned only once it's off by 0.05 degrees: every
		// turn throws away the sun's cached shadow pages, and the clock turns it a little every frame.
		if (FVector::DotProduct(Sun->GetActorForwardVector(), K.SunDirection) < FMath::Cos(FMath::DegreesToRadians(0.05)))
		{
			Sun->SetActorRotation(K.SunDirection.Rotation());
		}
		if (ULightComponent* Light = Sun->GetLightComponent())
		{
			Light->SetLightColor(Tint); // (only sent when the 8-bit colour changes)
			const float Intensity = Brightness * CVarNoolithSunIntensity.GetValueOnGameThread();
			if (IntensityChanged(Pushed.SunIntensity, Intensity))
			{
				Light->SetIntensity(Intensity);
				Pushed.SunIntensity = Intensity;
			}
		}
	}

	// Sky light: X-Ray's sky ambient is 2 x hemisphere_color.
	if (Sky.IsValid())
	{
		float Brightness = 0.0f;
		const FLinearColor Tint = Normalised(K.HemiColor, Brightness);
		if (USkyLightComponent* Light = Sky->GetLightComponent())
		{
			Light->SetLightColor(Tint);
			const float Intensity = 2.0f * Brightness * CVarNoolithSkyIntensity.GetValueOnGameThread();
			if (IntensityChanged(Pushed.SkyIntensity, Intensity))
			{
				Light->SetIntensity(Intensity);
				Pushed.SkyIntensity = Intensity;
			}
		}
	}

	if (PostProcess.IsValid())
	{
		PostProcess->Settings.bOverride_AutoExposureBias = true;
		PostProcess->Settings.AutoExposureBias = CVarNoolithExposure.GetValueOnGameThread();
	}

	CurrentAmbient = K.Ambient;
	ApplySky(K);

	// Fog: X-Ray fades linearly from fog_near = (1 - fog_density) * 0.85 * fog_distance to
	// fog_far = 0.99 * fog_distance. Unreal's fog is exponential: start at fog_near and pick the
	// density that reaches ~95% at fog_far (Unreal: transmittance = 2^-(density / 1000 * cm)).
	if (Fog.IsValid() && CVarNoolithWeatherFog.GetValueOnGameThread() != 0)
	{
		if (UExponentialHeightFogComponent* Component = Fog->GetComponent())
		{
			const float SpanCm = FMath::Max(K.FogFar - K.FogNear, 100.0f);
			const float StartCm = K.FogNear;
			const float Density = CVarNoolithFogScale.GetValueOnGameThread() * 4.32f * 1000.0f / SpanCm;
			// Each change rebuilds the fog's render state: sent once it has moved by half a percent
			// (start, density) or a little in colour.
			const bool bNewFog = Pushed.FogComponent.Get() != Component;
			if (bNewFog)
			{
				Pushed.FogComponent = Component;
				Component->SetFogHeightFalloff(0.001f); // X-Ray fog doesn't thin with height
			}
			if (bNewFog || FMath::Abs(StartCm - Pushed.FogStart) > 0.005f * FMath::Max(Pushed.FogStart, 100.0f))
			{
				Component->SetStartDistance(StartCm);
				Pushed.FogStart = StartCm;
			}
			if (bNewFog || FMath::Abs(Density - Pushed.FogDensity) > 0.005f * FMath::Max(Pushed.FogDensity, 1e-6f))
			{
				Component->SetFogDensity(Density);
				Pushed.FogDensity = Density;
			}
			if (bNewFog || !K.FogColor.Equals(Pushed.FogColor, 0.002f))
			{
				Component->SetFogInscatteringColor(K.FogColor);
				Pushed.FogColor = K.FogColor;
			}
			// X-Ray doesn't fog its sky; keep the fog off the sky dome (50 km away).
			if (FFloatProperty* Cutoff = FindFProperty<FFloatProperty>(UExponentialHeightFogComponent::StaticClass(), TEXT("FogCutoffDistance")))
			{
				const bool bClearSky = SkyDome.IsValid() && !SkyDome->IsHidden() && CVarNoolithSkyFog.GetValueOnGameThread() == 0;
				const float Wanted = bClearSky ? 2000000.0f : 0.0f;
				if (Cutoff->GetPropertyValue_InContainer(Component) != Wanted)
				{
					Cutoff->SetPropertyValue_InContainer(Component, Wanted);
					Component->MarkRenderStateDirty();
				}
			}
		}
	}
	else
	{
		Pushed.FogComponent.Reset(); // the map's own fog settings meanwhile: all sent again when back on
	}
}

void UNoolithEnvironmentSubsystem::ApplySky(const FUnrealWeather& K)
{
	UWorld* World = GetWorld();
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World);
	if (!World || !Assets)
	{
		return;
	}

	// The two cube maps around the current time (X-Ray blends them by the time weight).
	auto LoadSky = [&](const FString& Name) -> UTextureCube*
	{
		if (Name.IsEmpty() || MissingSkies.Contains(Name))
		{
			return nullptr;
		}
		FString Error;
		UTextureCube* Cube = Cast<UTextureCube>(Assets->TryLoadTexture(Name, Error));
		if (!Cube)
		{
			MissingSkies.Add(Name);
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: sky %s: %s"), *Name, Error.IsEmpty() ? TEXT("not a cube map") : *Error);
		}
		return Cube;
	};
	const bool bWantGameSky = CVarNoolithGameSky.GetValueOnGameThread() != 0;
	UTextureCube* SkyA = bWantGameSky ? LoadSky(K.SkyTexture) : nullptr;
	UTextureCube* SkyB = bWantGameSky ? LoadSky(K.SkyTextureB) : nullptr;
	if (SkyA && !SkyB)
	{
		SkyB = SkyA;
	}
	const bool bGameSky = SkyA != nullptr;

	if (bGameSky && !SkyMaterial)
	{
		UMaterialInterface* Base = LoadObject<UMaterialInterface>(nullptr, TEXT("/Game/Noolith/Materials/M_NoolithSky.M_NoolithSky"));
		if (Base)
		{
			SkyMaterial = UMaterialInstanceDynamic::Create(Base, this);
			// A new material: every parameter goes to it again.
			Pushed.Scalars.Reset();
			Pushed.Vectors.Reset();
			Pushed.Textures.Reset();
		}
		else
		{
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: /Game/Noolith/Materials/M_NoolithSky is missing; run noolith.CreateBaseMaterials. Using Unreal's sky."));
			CVarNoolithGameSky.AsVariable()->Set(0, FNoolithSettings::SetBy);
			return;
		}
	}

	if (bGameSky && !SkyDome.IsValid())
	{
		// A large sphere that follows the camera, drawn with the sky material.
		UStaticMesh* Sphere = LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Sphere.Sphere"));
		AStaticMeshActor* Dome = Sphere ? World->SpawnActor<AStaticMeshActor>() : nullptr;
		if (Dome)
		{
			Dome->SetMobility(EComponentMobility::Movable);
			UStaticMeshComponent* Mesh = Dome->GetStaticMeshComponent();
			Mesh->SetStaticMesh(Sphere);
			Mesh->SetMaterial(0, SkyMaterial);
			Mesh->SetCollisionEnabled(ECollisionEnabled::NoCollision);
			Mesh->SetCastShadow(false);
			Mesh->bVisibleInRayTracing = false;
			Mesh->bAffectDistanceFieldLighting = false;
			Mesh->bAffectDynamicIndirectLighting = false;
			Dome->SetActorScale3D(FVector(100000.0f)); // 50 km radius
			Dome->Tags.Add(TEXT("Noolith")); // kept when a level clears the map
			SkyDome = Dome;
		}
	}

	// The game sky replaces Unreal's sky atmosphere, unless noolith.SkyAtmosphere keeps both
	// (the dome still covers the atmosphere's sky, but its haze and light remain).
	const bool bAtmosphere = !bGameSky || CVarNoolithSkyAtmosphere.GetValueOnGameThread() != 0;
	for (TActorIterator<ASkyAtmosphere> It(World); It; ++It)
	{
		if (USkyAtmosphereComponent* Atmosphere = It->GetComponent())
		{
			if (Atmosphere->IsVisible() != bAtmosphere)
			{
				Atmosphere->SetVisibility(bAtmosphere);
			}
		}
	}
	if (SkyDome.IsValid())
	{
		SkyDome->SetActorHiddenInGame(!bGameSky);
	}
	if (!bGameSky || !SkyDome.IsValid())
	{
		return;
	}

	if (APlayerController* PC = World->GetFirstPlayerController())
	{
		if (PC->PlayerCameraManager)
		{
			SkyDome->SetActorLocation(PC->PlayerCameraManager->GetCameraLocation());
		}
	}
	// Only what has changed (the blend and colours creep every frame; a step of 1/1000 doesn't show).
	auto PushTexture = [this](const FName Name, UTexture* Value)
	{
		const TWeakObjectPtr<UObject>* Sent = Pushed.Textures.Find(Name);
		if (!Sent || Sent->Get() != Value)
		{
			SkyMaterial->SetTextureParameterValue(Name, Value);
			Pushed.Textures.Add(Name, Value);
		}
	};
	auto PushScalar = [this](const FName Name, float Value, float Tolerance)
	{
		const float* Sent = Pushed.Scalars.Find(Name);
		if (!Sent || FMath::Abs(*Sent - Value) > Tolerance)
		{
			SkyMaterial->SetScalarParameterValue(Name, Value);
			Pushed.Scalars.Add(Name, Value);
		}
	};
	auto PushVector = [this](const FName Name, const FLinearColor& Value, float Tolerance)
	{
		const FLinearColor* Sent = Pushed.Vectors.Find(Name);
		if (!Sent || !Sent->Equals(Value, Tolerance))
		{
			SkyMaterial->SetVectorParameterValue(Name, Value);
			Pushed.Vectors.Add(Name, Value);
		}
	};
	PushTexture(TEXT("SkyA"), SkyA);
	PushTexture(TEXT("SkyB"), SkyB);
	PushScalar(TEXT("SkyBlend"), K.SkyBlend, 0.001f);
	PushScalar(TEXT("SkyRotation"), K.SkyRotation, 0.0005f);
	PushVector(TEXT("SkyColor"), K.SkyColor, 0.001f);
	PushScalar(TEXT("SkyIntensity"), CVarNoolithSkyDomeIntensity.GetValueOnGameThread(), 0.0f);

	// Clouds (the two hours' cloud textures, blended like the sky).
	auto LoadClouds = [&](const FString& Name) -> UTexture*
	{
		if (Name.IsEmpty() || MissingSkies.Contains(Name))
		{
			return nullptr;
		}
		FString Error;
		UTexture* Texture = Assets->TryLoadTexture(Name, Error);
		if (!Texture)
		{
			MissingSkies.Add(Name);
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: clouds %s: %s"), *Name, *Error);
		}
		return Texture;
	};
	UTexture* CloudsA = CVarNoolithClouds.GetValueOnGameThread() != 0 ? LoadClouds(K.CloudsTexture) : nullptr;
	UTexture* CloudsB = CloudsA ? LoadClouds(K.CloudsTextureB) : nullptr;
	if (!CloudsB)
	{
		CloudsB = CloudsA;
	}
	if (CloudsA)
	{
		PushTexture(TEXT("CloudsA"), CloudsA);
		PushTexture(TEXT("CloudsB"), CloudsB);
	}
	PushScalar(TEXT("CloudsBlend"), K.SkyBlend, 0.001f);
	PushVector(TEXT("CloudsColor"), CloudsA ? K.CloudsColor : FLinearColor(0, 0, 0, 0), 0.001f);
}

void UNoolithEnvironmentSubsystem::Tick(float DeltaTime)
{
	Super::Tick(DeltaTime);
	if (!bBegun || CVarNoolithEnvironment.GetValueOnGameThread() == 0)
	{
		return;
	}
	if (LoadedGame != GameName())
	{
		LoadGameSettings(); // first tick, or noolith.Game changed
	}
	const float Previous = TimeOfDay;
	const float GameSeconds = DeltaTime * GetTimeFactor();
	TimeOfDay = FMath::Fmod(TimeOfDay + GameSeconds, DayLength);
	UpdateDynamicWeather(Previous);
	Apply();
}

void UNoolithEnvironmentSubsystem::UpdateDynamicWeather(float PreviousTime)
{
	// Call of Pripyat's weather manager picks the next weather on the hour, by the graph's chances.
	if (!bDynamicWeather || bScriptedWeather || CVarNoolithDynamicWeather.GetValueOnGameThread() == 0 || !noolith_weather_hour_changed(PreviousTime, TimeOfDay))
	{
		return;
	}
	const NoolithWeatherConfigs* Weathers = GetConfigs();
	const FString Weather = Weathers ? NoolithToString(noolith_weather_configs_pick_dynamic(Weathers, FMath::FRand())) : FString();
	if (!Weather.IsEmpty())
	{
		if (Weather != WeatherName)
		{
			UE_LOG(LogNoolith, Display, TEXT("Noolith: the weather turns %s"), *Weather);
			ChangeWeather(Weather, true);
		}
	}
}

// ---- Ambient sounds ------------------------------------------------------------------------------

TArray<FNoolithAmbientChannel> UNoolithEnvironmentSubsystem::GetAmbientChannels(const FString& Ambient) const
{
	TArray<FNoolithAmbientChannel> Channels;
	const NoolithWeatherConfigs* Weathers = GetConfigs();
	if (!Weathers || Ambient.IsEmpty())
	{
		return Channels;
	}
	const FNoolithUtf8 AmbientText(Ambient.ToLower());
	noolith_weather_configs_each_ambient_channel(Weathers, AmbientText.Str(), &AddAmbientChannel, &Channels);
	return Channels;
}

// ---- Console ------------------------------------------------------------------------------------

static FAutoConsoleCommandWithWorldAndArgs GNoolithTime(
	TEXT("noolith.Time"),
	TEXT("noolith.Time [hh:mm] - show or set the game time of day, e.g. noolith.Time 21:30."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		UNoolithEnvironmentSubsystem* Environment = UNoolithEnvironmentSubsystem::Get(World);
		if (!Environment)
		{
			UE_LOG(LogNoolith, Warning, TEXT("noolith.Time needs a running game (Play)."));
			return;
		}
		if (Args.Num() > 0)
		{
			float Seconds = 0.0f;
			const FNoolithUtf8 TimeText(Args[0].Contains(TEXT(":")) ? Args[0] : Args[0] + TEXT(":00"));
			if (!noolith_weather_parse_time(TimeText.Str(), &Seconds))
			{
				UE_LOG(LogNoolith, Warning, TEXT("Usage: noolith.Time hh:mm"));
				return;
			}
			Environment->SetTimeOfDay(Seconds);
		}
		UE_LOG(LogNoolith, Display, TEXT("Noolith: time %s"), *Environment->Describe());
	}));

static FAutoConsoleCommandWithWorldAndArgs GNoolithWeather(
	TEXT("noolith.Weather"),
	TEXT("noolith.Weather [name] - switch weather, or list the game's weathers (e.g. default, rain in Shadow of Chernobyl; default_clear, default_rain in Call of Pripyat)."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		UNoolithEnvironmentSubsystem* Environment = UNoolithEnvironmentSubsystem::Get(World);
		if (!Environment)
		{
			UE_LOG(LogNoolith, Warning, TEXT("noolith.Weather needs a running game (Play)."));
			return;
		}
		if (Args.Num() == 0 || !Environment->SetWeather(Args[0]))
		{
			if (Args.Num() > 0)
			{
				UE_LOG(LogNoolith, Warning, TEXT("Noolith: no weather '%s'."), *Args[0]);
			}
			UE_LOG(LogNoolith, Display, TEXT("Noolith: weathers: %s (current: %s)"), *FString::Join(Environment->GetWeatherNamesForConsole(), TEXT(", ")), *Environment->GetWeatherName());
		}
	}));

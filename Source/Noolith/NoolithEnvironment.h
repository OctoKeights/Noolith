#pragma once

#include "CoreMinimal.h"
#include "Subsystems/WorldSubsystem.h"
#include "NoolithEnvironment.generated.h"

class ADirectionalLight;
class ASkyLight;
class AExponentialHeightFog;
class APostProcessVolume;
class UMaterialInstanceDynamic;

/** One hour of an X-Ray weather (a "[hh:mm:ss]" section of configs/environment/weathers/<name>.ltx). */
struct FNoolithWeatherKey
{
	float Time = 0.0f;          // seconds since midnight
	FLinearColor SunColor = FLinearColor::Black;
	FLinearColor HemiColor = FLinearColor::Black;
	FLinearColor SkyColor = FLinearColor::Black;
	FLinearColor FogColor = FLinearColor::Black;
	float FogDensity = 0.0f;
	float FogDistance = 1000.0f; // metres
	float RainDensity = 0.0f;
	float SunAzimuth = 0.0f;     // degrees, added to the dynamic sun's azimuth
	bool bHasSunDir = false;     // fixed sun direction (Shadow of Chernobyl / Clear Sky "sun_dir")
	FVector SunDir = FVector::DownVector; // Unreal space
	FString SkyTexture;          // cube map, e.g. "sky\sky_14_cube"
	FString Ambient;             // ambient sound set: "ambient" (Call of Pripyat) / "env_ambient" (older games)
	float SkyRotation = 0.0f;    // radians
	FLinearColor CloudsColor = FLinearColor(0, 0, 0, 0); // rgb (x0.5 x multiplier, as X-Ray loads it), a = cover
	FString CloudsTexture;       // e.g. "sky\sky_oblaka"

	// Filled by Evaluate: X-Ray blends the sky cube maps of the two keys around the time.
	FString SkyTextureB;
	float SkyBlend = 0.0f;
	FString CloudsTextureB;
};

/** One of X-Ray's ambient sound channels (CEnvAmbient::SSndChannel): random sounds around the listener. */
struct FNoolithAmbientChannel
{
	TArray<FString> Sounds;
	FVector2D Distance = FVector2D(10.0, 50.0); // metres
	FIntVector4 Period = FIntVector4(0, 0, 0, 0); // ms: first sound after X..Y, then every Z..W
};

/**
 * The games' day/night cycle, driving Unreal's sun, sky light and fog.
 *
 * Ported from X-Ray's CEnvironment (xrEngine/Environment*.cpp):
 *  - game time runs at alife.ltx time_factor (10 in Call of Pripyat: a day lasts 2.4 hours),
 *    starting at alife.ltx start_time;
 *  - the weather's hourly keys are blended linearly between the two around the current time;
 *  - the sun follows X-Ray's "dynamic sun" (calculate_dynamic_sun_dir: real solar position at
 *    the Zone's latitude), its colour faded out below 1-3 degrees of elevation, unless the weather
 *    gives a fixed sun_dir.
 * Unreal does the lighting: the weather sets the sun's colour/brightness and direction, the sky
 * light's colour/brightness (from the hemisphere colour) and the height fog (colour, start and
 * density from fog_distance/fog_density, as X-Ray's fog_near/fog_far).
 *
 * The sky is the game's own: its cube maps on a sky dome (M_NoolithSky), blended between the hours
 * and tinted with sky_color as X-Ray does, instead of Unreal's sky atmosphere (noolith.GameSky 0 to
 * use the atmosphere instead).
 *
 * Both weather formats are read: Call of Pripyat's configs/environment/weathers/<name>.ltx (one
 * [hh:mm:ss] section per hour) and Shadow of Chernobyl / Clear Sky's [weathers] list in
 * config(s)/weathers/environment.ltx, whose weathers name one section per hour.
 *
 * Clouds: X-Ray's cloud layer (clouds.vs/ps: the weather's clouds_texture scrolled at two scales,
 * tinted with clouds_color, fading towards the horizon) is drawn by the sky material too.
 *
 * Weather changes blend over to the new weather instead of switching at once (as X-Ray does: the
 * current state is mixed into the new weather's next hour). In Call of Pripyat the weather also
 * changes by itself, every game hour, by the chances in environment/dynamic_weather_graphs.ltx
 * (clear, cloudy, rain, thunder), like its weather manager; noolith.DynamicWeather 0 keeps it.
 *
 * Uses the first directional light, sky light and height fog in the world, adding them if missing.
 * Console: noolith.Time [hh:mm], noolith.TimeFactor, noolith.Weather <name>, noolith.Environment 0/1,
 * noolith.DynamicWeather 0/1, noolith.GameSky 0/1, noolith.Clouds 0/1, noolith.SkyAtmosphere 0/1, noolith.SkyFog 0/1, noolith.WeatherFog 0/1, noolith.SunIntensity, noolith.SkyIntensity, noolith.SkyDomeIntensity, noolith.FogScale.
 */
UCLASS()
class NOOLITH_API UNoolithEnvironmentSubsystem : public UTickableWorldSubsystem
{
	GENERATED_BODY()

public:
	static UNoolithEnvironmentSubsystem* Get(const UWorld* World);

	virtual void OnWorldBeginPlay(UWorld& InWorld) override;
	virtual void Tick(float DeltaTime) override;
	virtual TStatId GetStatId() const override;
	virtual bool DoesSupportWorldType(const EWorldType::Type WorldType) const override;

	/** Seconds since midnight, game time. */
	UFUNCTION(BlueprintPure, Category = "Noolith")
	float GetTimeOfDay() const { return TimeOfDay; }

	UFUNCTION(BlueprintCallable, Category = "Noolith")
	void SetTimeOfDay(float Seconds);

	UFUNCTION(BlueprintPure, Category = "Noolith")
	FString GetWeatherName() const { return WeatherName; }

	/** Loads a weather of the selected game by name ("default", "default_clear", "rain", ...), at once. */
	UFUNCTION(BlueprintCallable, Category = "Noolith")
	bool SetWeather(const FString& Name);

	/** Changes to a weather gradually (over to the new weather's next hour), as the game does. */
	UFUNCTION(BlueprintCallable, Category = "Noolith")
	bool BlendToWeather(const FString& Name);

	/** The current hour's ambient sound set ("" if none). */
	FString GetCurrentAmbient() const { return CurrentAmbient; }

	/** The sound channels of an ambient set, from the game's configs (all three games' layouts). */
	TArray<FNoolithAmbientChannel> GetAmbientChannels(const FString& Ambient) const;

	/** Names of the selected game's weathers (both formats). */
	TArray<FString> WeatherNames() const;
	TArray<FString> GetWeatherNamesForConsole() const { return WeatherNames(); }

	/** Game time speed: the game's time_factor unless overridden with noolith.TimeFactor. */
	float GetTimeFactor() const;

	/** "09:00 (default_clear, x10)" */
	FString Describe() const;

private:
	void LoadGameSettings();
	void FindOrSpawnActors();
	void Apply();
	void ApplySky(const FNoolithWeatherKey& Key);
	FNoolithWeatherKey Evaluate(float Time) const;
	bool ChangeWeather(const FString& Name, bool bSmooth);
	void UpdateDynamicWeather(float PreviousTime);

	/** Mixing the weather we came from into the new one (game seconds). */
	FNoolithWeatherKey TransitionFrom;
	float TransitionTotal = 0.0f;
	float TransitionLeft = 0.0f;
	FNoolithWeatherKey LastApplied;
	bool bHasLastApplied = false;

	/** Call of Pripyat dynamic weather: weather name -> chance. */
	TArray<TPair<FString, float>> WeatherGraph;


	TArray<FNoolithWeatherKey> Keys;
	FString LoadedGame;
	FString WeatherName;
	float TimeOfDay = 9.0f * 3600.0f;
	float GameTimeFactor = 10.0f;

	TWeakObjectPtr<ADirectionalLight> Sun;
	TWeakObjectPtr<ASkyLight> Sky;
	TWeakObjectPtr<AExponentialHeightFog> Fog;
	TWeakObjectPtr<APostProcessVolume> PostProcess; // exposure (noolith.Exposure)
	TWeakObjectPtr<AActor> SkyDome;

	UPROPERTY(Transient)
	TObjectPtr<UMaterialInstanceDynamic> SkyMaterial;

	TSet<FString> MissingSkies;
	FString CurrentAmbient;
	bool bBegun = false;
};

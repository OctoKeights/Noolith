#pragma once

#include "CoreMinimal.h"
#include "Subsystems/WorldSubsystem.h"

#include "noolith.h"

#include <memory>

#include "NoolithEnvironment.generated.h"

class ADirectionalLight;
class ASkyLight;
class AExponentialHeightFog;
class APostProcessVolume;
class UMaterialInstanceDynamic;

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
 * X-Ray's CEnvironment (xrEngine/Environment*.cpp), whose reading and maths are in the core
 * (NoolithWeatherConfigs, NoolithWeatherCycle); this subsystem
 * runs the clock, converts X-Ray's values to Unreal's units and space and sends them to Unreal:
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
 * hour being blended to is kept, and from there the new weather's next hour is blended to). In Call of Pripyat the weather also
 * changes by itself, every game hour, by the chances in environment/dynamic_weather_graphs.ltx
 * (clear, cloudy, rain, thunder), like its weather manager; noolith.DynamicWeather 0 keeps it, and
 * so does the game's own weather manager once its scripts run (level.set_weather).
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
	/**
	 * The games' post-process effectors on the picture (emissions, psi fields, night vision,
	 * fades): the colour's gain, saturation and offset and the film grain of our post-process
	 * volume. X-Ray's blur and double image aren't drawn yet.
	 */
	void SetScriptPostProcess(bool bActive, const FLinearColor& Base, const FLinearColor& Add, float Gray, float NoiseIntensity);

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

	/**
	 * The scripts' level.set_weather(name, now): the weather by name, at once or blended on. From
	 * the first call the game's own weather manager (level_weathers.script) drives the weather,
	 * and this subsystem's hourly changes stop (they'd pick a second weather each hour).
	 */
	bool SetScriptWeather(const FString& Name, bool bNow);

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
	/** The weather at a moment (NoolithWeatherMix) in Unreal's units and space. */
	struct FUnrealWeather
	{
		FLinearColor SunColor = FLinearColor::Black;
		FVector SunDirection = FVector::DownVector; // the way the sunlight goes
		FLinearColor HemiColor = FLinearColor::Black;
		FLinearColor SkyColor = FLinearColor::Black;
		FLinearColor FogColor = FLinearColor::Black;
		float FogNear = 0.0f; // cm: X-Ray's fog starts here
		float FogFar = 0.0f;  // and is full here
		float SkyRotation = 0.0f; // radians
		FLinearColor CloudsColor = FLinearColor(0, 0, 0, 0); // rgb, a = cover
		// The two hours' sky cube maps and cloud textures, blended by SkyBlend.
		FString SkyTexture;
		FString SkyTextureB;
		FString CloudsTexture;
		FString CloudsTextureB;
		float SkyBlend = 0.0f;
		FString Ambient; // ambient sound set
	};
	/** The one X-Ray -> Unreal conversion of the weather. */
	static FUnrealWeather ToUnreal(const NoolithWeatherMix& Mix);

	void LoadGameSettings();
	void FindOrSpawnActors();
	void Apply();
	void ApplySky(const FUnrealWeather& K);
	bool ChangeWeather(const FString& Name, bool bSmooth);
	void UpdateDynamicWeather(float PreviousTime);
	/** The selected game's weather configs, read once per game (nullptr without a converted game). */
	const NoolithWeatherConfigs* GetConfigs() const;

	/** X-Ray's weather state (NoolithWeatherCycle): the weather and the two hours being blended. */
	std::unique_ptr<NoolithWeatherCycle, decltype(&noolith_weather_cycle_free)> Cycle{noolith_weather_cycle_new(), &noolith_weather_cycle_free};
	mutable std::unique_ptr<NoolithWeatherConfigs, decltype(&noolith_weather_configs_free)> Configs{nullptr, &noolith_weather_configs_free};
	mutable FString ConfigsDir;

	/** Call of Pripyat's dynamic weather: the configs have its chances. */
	bool bDynamicWeather = false;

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
	bool bScriptedWeather = false; // the game's scripts set the weather (SetScriptWeather)

	/**
	 * What was last sent to the lights, fog and sky material: the clock moves them a little every
	 * frame, and a frame only sends what has changed noticeably (a moved sun throws away its cached
	 * shadows; a changed fog rebuilds its render state).
	 */
	struct FPushed
	{
		float SunIntensity = -1.0f;
		float SkyIntensity = -1.0f;
		TWeakObjectPtr<UObject> FogComponent; // the fog the values below went to
		float FogStart = -1.0f;
		float FogDensity = -1.0f;
		FLinearColor FogColor = FLinearColor(-1.0f, -1.0f, -1.0f, -1.0f);
		TMap<FName, float> Scalars;
		TMap<FName, FLinearColor> Vectors;
		TMap<FName, TWeakObjectPtr<UObject>> Textures;
	};
	FPushed Pushed;
};

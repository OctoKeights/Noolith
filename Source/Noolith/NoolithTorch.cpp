#include "NoolithTorch.h"
#include "NoolithPopulation.h"

#include "NoolithData/Ini.h"

#include "Dom/JsonObject.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

#include <cstdlib>
#include <string>

namespace NoolithTorchConfig
{
	constexpr const char* Definition = "torch_definition"; // TORCH_DEFINITION

	/** The *_r2 value if there is one (the DX9+ renderers), otherwise the plain one. */
	const std::string* R2(const noolith::Ini& Def, const char* Key)
	{
		const std::string* V = Def.ReadString(Definition, std::string(Key) + "_r2");
		return V ? V : Def.ReadString(Definition, Key);
	}

	/** r_fcolor: "r,g,b[,a]". */
	bool Colour(const std::string* Value, FLinearColor& Out)
	{
		TArray<FString> Parts;
		if (!Value || FString(UTF8_TO_TCHAR(Value->c_str())).ParseIntoArray(Parts, TEXT(","), true) < 3)
		{
			return false;
		}
		Out = FLinearColor(FCString::Atof(*Parts[0]), FCString::Atof(*Parts[1]), FCString::Atof(*Parts[2]));
		return true;
	}
}

bool NoolithLoadTorchDef(const FString& DataDir, FNoolithTorchDef& Out)
{
	// [device_torch] of the game's settings (pSettings: system.ltx with the item configs).
	const TSharedPtr<const FNoolithGameConfig> Settings = FNoolithGameConfig::Get(DataDir);
	FString Value;
	if (!Settings)
	{
		return false;
	}
	if (Settings->Value(TEXT("device_torch"), TEXT("snd_turn_on"), Value))
	{
		Out.SoundOn = Value;
	}
	if (Settings->Value(TEXT("device_torch"), TEXT("snd_turn_off"), Value))
	{
		Out.SoundOff = Value;
	}
	FString Visual;
	if (!Settings->Value(TEXT("device_torch"), TEXT("visual"), Visual))
	{
		return false;
	}

	// The model's user data, from the converted models' index.
	FString Model = Visual.ToLower().Replace(TEXT("\\"), TEXT("/"));
	if (Model.EndsWith(TEXT(".ogf")))
	{
		Model.LeftChopInline(4);
	}
	FString Json;
	TSharedPtr<FJsonObject> Root;
	if (!FFileHelper::LoadFileToString(Json, *FPaths::Combine(DataDir, TEXT("models.json"))) ||
		!FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Json), Root) || !Root.IsValid())
	{
		return false;
	}
	const TSharedPtr<FJsonObject>* Models = nullptr;
	const TSharedPtr<FJsonObject>* Entry = nullptr;
	FString UserData;
	if (!Root->TryGetObjectField(TEXT("models"), Models) || !(*Models)->TryGetObjectField(TEXT("meshes/") + Model, Entry) ||
		!(*Entry)->TryGetStringField(TEXT("userData"), UserData))
	{
		return false;
	}
	// The model's user data is an ini of its own (CKinematics::LL_UserData), whose #includes (e.g.
	// "models\objects\light_night.ltx") are relative to the config folder.
	const noolith::Ini Def(TCHAR_TO_UTF8(*UserData), TCHAR_TO_UTF8(*Settings->ConfigDir), &noolith::IniReadDiskFile, &noolith::IniListDiskFiles);
	if (!Def.SectionExist(NoolithTorchConfig::Definition))
	{
		return false;
	}

	NoolithTorchConfig::Colour(NoolithTorchConfig::R2(Def, "color"), Out.Color);
	NoolithTorchConfig::Colour(NoolithTorchConfig::R2(Def, "omni_color"), Out.OmniColor);
	if (const std::string* Range = NoolithTorchConfig::R2(Def, "range"))
	{
		Out.Range = static_cast<float>(std::atof(Range->c_str())) * 100.0f;
	}
	if (const std::string* Range = NoolithTorchConfig::R2(Def, "omni_range"))
	{
		Out.OmniRange = static_cast<float>(std::atof(Range->c_str())) * 100.0f;
	}
	if (const std::string* Angle = Def.ReadString(NoolithTorchConfig::Definition, "spot_angle"))
	{
		Out.SpotAngle = static_cast<float>(std::atof(Angle->c_str()));
	}
	if (const std::string* Texture = Def.ReadString(NoolithTorchConfig::Definition, "spot_texture"))
	{
		Out.SpotTexture = UTF8_TO_TCHAR(Texture->c_str());
	}
	return true;
}

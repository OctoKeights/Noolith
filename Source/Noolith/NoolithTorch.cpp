#include "NoolithTorch.h"

#include "Dom/JsonObject.h"
#include "HAL/FileManager.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

namespace NoolithTorchConfig
{
	using FSection = TMap<FString, FString>;

	/** [Name] from ini text: key = value, ';' comments (no inheritance: these sections don't use it). */
	bool FindSection(const FString& Text, const FString& Name, FSection& Out)
	{
		TArray<FString> Lines;
		Text.ParseIntoArrayLines(Lines);
		bool bIn = false, bFound = false;
		for (FString Line : Lines)
		{
			int32 Comment;
			if (Line.FindChar(TEXT(';'), Comment))
			{
				Line.LeftInline(Comment);
			}
			Line.TrimStartAndEndInline();
			if (Line.StartsWith(TEXT("[")))
			{
				int32 Close;
				bIn = Line.FindChar(TEXT(']'), Close) && Line.Mid(1, Close - 1).TrimStartAndEnd().Equals(Name, ESearchCase::IgnoreCase);
				bFound |= bIn;
				continue;
			}
			FString Key, Value;
			if (bIn && Line.Split(TEXT("="), &Key, &Value))
			{
				Out.Add(Key.TrimStartAndEnd().ToLower(), Value.TrimStartAndEnd());
			}
		}
		return bFound;
	}

	/** The *_r2 value if there is one (the DX9+ renderers), otherwise the plain one. */
	const FString* R2(const FSection& S, const TCHAR* Key)
	{
		const FString* V = S.Find(FString(Key) + TEXT("_r2"));
		return V ? V : S.Find(Key);
	}

	bool Colour(const FString* Value, FLinearColor& Out)
	{
		TArray<FString> Parts;
		if (!Value || Value->ParseIntoArray(Parts, TEXT(","), true) < 3)
		{
			return false;
		}
		Out = FLinearColor(FCString::Atof(*Parts[0]), FCString::Atof(*Parts[1]), FCString::Atof(*Parts[2]));
		return true;
	}

	FString ConfigDir(const FString& DataDir)
	{
		const FString Configs = FPaths::Combine(DataDir, TEXT("configs"));
		return IFileManager::Get().DirectoryExists(*Configs) ? Configs : FPaths::Combine(DataDir, TEXT("config"));
	}
}

bool NoolithLoadTorchDef(const FString& DataDir, FNoolithTorchDef& Out)
{
	// [device_torch] is in misc/items.ltx (or another file of the item configs).
	const FString Config = NoolithTorchConfig::ConfigDir(DataDir);
	TArray<FString> Files;
	IFileManager::Get().FindFilesRecursive(Files, *FPaths::Combine(Config, TEXT("misc")), TEXT("*.ltx"), true, false);
	NoolithTorchConfig::FSection Item;
	for (const FString& File : Files)
	{
		FString Text;
		if (FFileHelper::LoadFileToString(Text, *File) && Text.Contains(TEXT("[device_torch]")) && NoolithTorchConfig::FindSection(Text, TEXT("device_torch"), Item))
		{
			break;
		}
	}
	if (const FString* On = Item.Find(TEXT("snd_turn_on")))
	{
		Out.SoundOn = *On;
	}
	if (const FString* Off = Item.Find(TEXT("snd_turn_off")))
	{
		Out.SoundOff = *Off;
	}
	const FString* Visual = Item.Find(TEXT("visual"));
	if (!Visual)
	{
		return false;
	}

	// The model's user data, from the converted models' index.
	FString Model = Visual->ToLower().Replace(TEXT("\\"), TEXT("/"));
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
	NoolithTorchConfig::FSection Def;
	if (!NoolithTorchConfig::FindSection(UserData, TEXT("torch_definition"), Def))
	{
		// #include "models\objects\light_night.ltx": relative to the config folder.
		int32 Include = UserData.Find(TEXT("#include"));
		int32 Open = INDEX_NONE, Close = INDEX_NONE;
		if (Include == INDEX_NONE || !UserData.Mid(Include).FindChar(TEXT('"'), Open))
		{
			return false;
		}
		const FString Rest = UserData.Mid(Include + Open + 1);
		FString Text;
		if (!Rest.FindChar(TEXT('"'), Close) ||
			!FFileHelper::LoadFileToString(Text, *FPaths::Combine(Config, Rest.Left(Close).Replace(TEXT("\\"), TEXT("/")))) ||
			!NoolithTorchConfig::FindSection(Text, TEXT("torch_definition"), Def))
		{
			return false;
		}
	}

	NoolithTorchConfig::Colour(NoolithTorchConfig::R2(Def, TEXT("color")), Out.Color);
	NoolithTorchConfig::Colour(NoolithTorchConfig::R2(Def, TEXT("omni_color")), Out.OmniColor);
	if (const FString* Range = NoolithTorchConfig::R2(Def, TEXT("range")))
	{
		Out.Range = FCString::Atof(**Range) * 100.0f;
	}
	if (const FString* Range = NoolithTorchConfig::R2(Def, TEXT("omni_range")))
	{
		Out.OmniRange = FCString::Atof(**Range) * 100.0f;
	}
	if (const FString* Angle = Def.Find(TEXT("spot_angle")))
	{
		Out.SpotAngle = FCString::Atof(**Angle);
	}
	if (const FString* Texture = Def.Find(TEXT("spot_texture")))
	{
		Out.SpotTexture = *Texture;
	}
	return true;
}

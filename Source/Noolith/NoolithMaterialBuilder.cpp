// Editor-only: creates Noolith's base materials (Noolith's own content, not game data).
//
// Run once in the editor console:  noolith.CreateBaseMaterials
// It writes /Game/Noolith/Materials/M_NoolithOpaque, M_NoolithMasked, M_NoolithTranslucent and two
// small default textures. Commit them (Content/Noolith/...). Converted game assets are applied to
// these at runtime through material instances (see UNoolithAssetSubsystem::GetMaterial).
//
// Parameters, all set at runtime:
//   Base     (texture, sRGB)   base colour; alpha = opacity for masked/translucent
//   Bump     (texture, linear) X-Ray *_bump:  normal in A,B,G, gloss in R
//   BumpX    (texture, linear) X-Ray *_bump#: normal error correction in R,G,B
//   UseBump  (scalar)          1 when Bump/BumpX are set
// Normal = normalize(Bump.agb + BumpX.rgb - 1), as in X-Ray's sload.h.

#if WITH_EDITOR

#include "Noolith.h"

#include "AssetRegistry/AssetRegistryModule.h"
#include "Engine/Texture2D.h"
#include "HAL/IConsoleManager.h"
#include "MaterialEditingLibrary.h"
#include "Materials/Material.h"
#include "Materials/MaterialExpressionAdd.h"
#include "Materials/MaterialExpressionAppendVector.h"
#include "Materials/MaterialExpressionConstant.h"
#include "Materials/MaterialExpressionConstant3Vector.h"
#include "Materials/MaterialExpressionLinearInterpolate.h"
#include "Materials/MaterialExpressionMultiply.h"
#include "Materials/MaterialExpressionNormalize.h"
#include "Materials/MaterialExpressionOneMinus.h"
#include "Materials/MaterialExpressionScalarParameter.h"
#include "Materials/MaterialExpressionSubtract.h"
#include "Materials/MaterialExpressionTextureSampleParameter2D.h"
#include "Misc/PackageName.h"
#include "UObject/Package.h"
#include "UObject/SavePackage.h"

namespace NoolithMaterialBuilder
{
	// Output indices of texture samples: 0 RGB, 1 R, 2 G, 3 B, 4 A, 5 RGBA
	constexpr int32 OutRGB = 0, OutR = 1, OutG = 2, OutB = 3, OutA = 4;

	/**
	 * Returns the asset at PackageName.Name, loading it if it's already on disk, or a new one.
	 * Running the command again then updates the existing assets in place (saving a package that
	 * is only partially loaded is a fatal error, and replacing a loaded asset with a new object
	 * would break whatever references it).
	 */
	template <typename T>
	static T* FindOrCreateAsset(const FString& PackageName, const FString& Name, bool& bOutCreated)
	{
		UPackage* Package = CreatePackage(*PackageName);
		if (FPackageName::DoesPackageExist(PackageName))
		{
			Package->FullyLoad();
		}
		T* Asset = FindObject<T>(Package, *Name);
		bOutCreated = Asset == nullptr;
		if (!Asset)
		{
			Asset = NewObject<T>(Package, *Name, RF_Public | RF_Standalone | RF_Transactional);
		}
		return Asset;
	}

	static bool SaveAsset(UObject* Asset, bool bCreated)
	{
		UPackage* Package = Asset->GetOutermost();
		if (bCreated)
		{
			FAssetRegistryModule::AssetCreated(Asset);
		}
		Package->MarkPackageDirty();
		const FString FileName = FPackageName::LongPackageNameToFilename(Package->GetName(), FPackageName::GetAssetPackageExtension());
		FSavePackageArgs Args;
		Args.TopLevelFlags = RF_Public | RF_Standalone;
		const bool bSaved = UPackage::SavePackage(Package, Asset, *FileName, Args);
		UE_LOG(LogNoolith, Display, TEXT("%s %s"), bSaved ? TEXT("Saved") : TEXT("FAILED to save"), *FileName);
		return bSaved;
	}

	static UTexture2D* CreateDefaultTexture(const FString& Name, FColor Color, bool bSrgb)
	{
		bool bCreated = false;
		UTexture2D* Texture = FindOrCreateAsset<UTexture2D>(TEXT("/Game/Noolith/Textures/") + Name, Name, bCreated);
		Texture->PreEditChange(nullptr);

		TArray<FColor> Pixels;
		Pixels.Init(Color, 16);
		Texture->Source.Init(4, 4, 1, 1, TSF_BGRA8, reinterpret_cast<const uint8*>(Pixels.GetData()));
		Texture->SRGB = bSrgb;
		Texture->CompressionSettings = bSrgb ? TC_Default : TC_Masks;
		Texture->MipGenSettings = TMGS_NoMipmaps;
		Texture->PostEditChange();
		SaveAsset(Texture, bCreated);
		return Texture;
	}

	template <typename T>
	static T* Add(UMaterial* Material, int32 X, int32 Y)
	{
		return Cast<T>(UMaterialEditingLibrary::CreateMaterialExpression(Material, T::StaticClass(), X, Y));
	}

	static UMaterialExpressionTextureSampleParameter2D* AddTexture(UMaterial* Material, const TCHAR* Name, UTexture2D* Default,
		EMaterialSamplerType Sampler, int32 X, int32 Y)
	{
		auto* E = Add<UMaterialExpressionTextureSampleParameter2D>(Material, X, Y);
		E->ParameterName = Name;
		E->Texture = Default;
		E->SamplerType = Sampler;
		return E;
	}

	static void CreateBaseMaterial(const FString& Name, EBlendMode Blend, UTexture2D* DefaultColor, UTexture2D* DefaultMask)
	{
		bool bCreated = false;
		UMaterial* Material = FindOrCreateAsset<UMaterial>(TEXT("/Game/Noolith/Materials/") + Name, Name, bCreated);
		Material->PreEditChange(nullptr);
		if (!bCreated)
		{
			// Rebuild the graph from scratch.
			UMaterialEditingLibrary::DeleteAllMaterialExpressions(Material);
		}

		Material->BlendMode = Blend;
		Material->TwoSided = Blend != BLEND_Opaque;
		Material->bUsedWithStaticLighting = true;
		Material->bUsedWithInstancedStaticMeshes = true;
		Material->bUsedWithSkeletalMesh = true;
		Material->bUsedWithNanite = true; // level meshes imported with noolith.ImportNanite
		if (Blend == BLEND_Translucent)
		{
			Material->TranslucencyLightingMode = TLM_Surface;
		}

		auto* Base = AddTexture(Material, TEXT("Base"), DefaultColor, SAMPLERTYPE_Color, -900, -300);
		auto* Bump = AddTexture(Material, TEXT("Bump"), DefaultMask, SAMPLERTYPE_Masks, -1300, 100);
		auto* BumpX = AddTexture(Material, TEXT("BumpX"), DefaultMask, SAMPLERTYPE_Masks, -1300, 400);
		auto* UseBump = Add<UMaterialExpressionScalarParameter>(Material, -700, 650);
		UseBump->ParameterName = TEXT("UseBump");
		UseBump->DefaultValue = 0.0f;

		// Normal = normalize(Bump.agb + BumpX.rgb - 1)
		auto* AppendAB = Add<UMaterialExpressionAppendVector>(Material, -1000, 100);
		AppendAB->A.Connect(OutA, Bump);
		AppendAB->B.Connect(OutB, Bump);
		auto* AppendABG = Add<UMaterialExpressionAppendVector>(Material, -850, 100);
		AppendABG->A.Connect(0, AppendAB);
		AppendABG->B.Connect(OutG, Bump);
		auto* AddError = Add<UMaterialExpressionAdd>(Material, -700, 150);
		AddError->A.Connect(0, AppendABG);
		AddError->B.Connect(OutRGB, BumpX);
		auto* MinusOne = Add<UMaterialExpressionSubtract>(Material, -550, 150);
		MinusOne->A.Connect(0, AddError);
		MinusOne->ConstB = 1.0f;
		auto* Normalize = Add<UMaterialExpressionNormalize>(Material, -400, 150);
		Normalize->VectorInput.Connect(0, MinusOne);
		auto* Flat = Add<UMaterialExpressionConstant3Vector>(Material, -400, 300);
		Flat->Constant = FLinearColor(0.0f, 0.0f, 1.0f);
		auto* NormalLerp = Add<UMaterialExpressionLinearInterpolate>(Material, -200, 200);
		NormalLerp->A.Connect(0, Flat);
		NormalLerp->B.Connect(0, Normalize);
		NormalLerp->Alpha.Connect(0, UseBump);

		// Roughness: X-Ray gloss is Bump.r squared; map to a plausible PBR roughness.
		auto* GlossScale = Add<UMaterialExpressionMultiply>(Material, -700, 450);
		GlossScale->A.Connect(OutR, Bump);
		GlossScale->ConstB = 0.8f;
		auto* Rough = Add<UMaterialExpressionOneMinus>(Material, -550, 450);
		Rough->Input.Connect(0, GlossScale);
		auto* RoughDefault = Add<UMaterialExpressionConstant>(Material, -550, 550);
		RoughDefault->R = 0.85f;
		auto* RoughLerp = Add<UMaterialExpressionLinearInterpolate>(Material, -200, 450);
		RoughLerp->A.Connect(0, RoughDefault);
		RoughLerp->B.Connect(0, Rough);
		RoughLerp->Alpha.Connect(0, UseBump);

		UMaterialEditorOnlyData* Data = Material->GetEditorOnlyData();
		Data->BaseColor.Connect(OutRGB, Base);
		Data->Normal.Connect(0, NormalLerp);
		Data->Roughness.Connect(0, RoughLerp);
		if (Blend == BLEND_Masked)
		{
			Data->OpacityMask.Connect(OutA, Base);
		}
		else if (Blend == BLEND_Translucent)
		{
			Data->Opacity.Connect(OutA, Base);
		}

		UMaterialEditingLibrary::RecompileMaterial(Material);
		Material->PostEditChange();
		SaveAsset(Material, bCreated);
	}

	static void CreateAll()
	{
		UTexture2D* DefaultColor = CreateDefaultTexture(TEXT("T_NoolithDefaultColor"), FColor(128, 128, 128, 255), true);
		UTexture2D* DefaultMask = CreateDefaultTexture(TEXT("T_NoolithDefaultMask"), FColor(128, 128, 128, 128), false);
		CreateBaseMaterial(TEXT("M_NoolithOpaque"), BLEND_Opaque, DefaultColor, DefaultMask);
		CreateBaseMaterial(TEXT("M_NoolithMasked"), BLEND_Masked, DefaultColor, DefaultMask);
		CreateBaseMaterial(TEXT("M_NoolithTranslucent"), BLEND_Translucent, DefaultColor, DefaultMask);
		UE_LOG(LogNoolith, Display, TEXT("Noolith base materials created in /Game/Noolith. Commit Content/Noolith."));
	}
}

static FAutoConsoleCommand GNoolithCreateBaseMaterials(
	TEXT("noolith.CreateBaseMaterials"),
	TEXT("Editor only: create (or overwrite) Noolith's base materials in /Game/Noolith/Materials."),
	FConsoleCommandDelegate::CreateStatic(&NoolithMaterialBuilder::CreateAll));

#endif // WITH_EDITOR

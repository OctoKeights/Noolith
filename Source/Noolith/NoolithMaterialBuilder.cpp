// Editor-only: creates Noolith's base materials (Noolith's own content, not game data).
//
// Run once in the editor console:  noolith.CreateBaseMaterials
// It writes /Game/Noolith/Materials/M_NoolithOpaque, M_NoolithMasked, M_NoolithFoliage, M_NoolithTranslucent, M_NoolithSky,
// M_NoolithTerrain, M_NoolithGrass, M_NoolithWater, M_NoolithGlass, M_NoolithParticle,
// M_NoolithParticleAdd, M_NoolithGpuParticle, M_NoolithGpuParticleAdd, M_NoolithTorchLight, M_NoolithHidden and small default textures. Commit them (Content/Noolith/...). Converted game assets are applied to
// these at runtime through material instances (see UNoolithAssetSubsystem::GetMaterial).
//
// Parameters, all set at runtime:
//   Base     (texture, sRGB)   base colour; alpha = opacity for masked/translucent
//   Bump     (texture, linear) X-Ray *_bump:  normal in A,B,G, gloss in R
//   BumpX    (texture, linear) X-Ray *_bump#: normal error correction in R,G,B
//   UseBump  (scalar)          1 when Bump/BumpX are set
// Normal = normalize(Bump.agb + BumpX.rgb - 1), as in X-Ray's sload.h.

#if WITH_EDITOR

#include "NoolithLog.h"
#include "NoolithBaseMaterials.h"

#include "Misc/FileHelper.h"

#include "AssetRegistry/AssetRegistryModule.h"
#include "Engine/Texture2D.h"
#include "Engine/TextureCube.h"
#include "HAL/IConsoleManager.h"
#include "MaterialEditingLibrary.h"
#include "Materials/Material.h"
#include "MaterialShared.h"
#include "RHI.h"
#include "Materials/MaterialExpressionAdd.h"
#include "Materials/MaterialExpressionAppendVector.h"
#include "Materials/MaterialExpressionCameraVectorWS.h"
#include "Materials/MaterialExpressionCameraPositionWS.h"
#include "Materials/MaterialExpressionConstant.h"
#include "Materials/MaterialExpressionConstant3Vector.h"
#include "Materials/MaterialExpressionCustom.h"
#include "Materials/MaterialExpressionLinearInterpolate.h"
#include "Materials/MaterialExpressionMultiply.h"
#include "Materials/MaterialExpressionNormalize.h"
#include "Materials/MaterialExpressionScalarParameter.h"
#include "Materials/MaterialExpressionSceneDepth.h"
#include "Materials/MaterialExpressionPixelDepth.h"
#include "Materials/MaterialExpressionSubtract.h"
#include "Materials/MaterialExpressionTextureSampleParameter2D.h"
#include "Materials/MaterialExpressionTextureCoordinate.h"
#include "Materials/MaterialExpressionTextureObjectParameter.h"
#include "Materials/MaterialExpressionTransform.h"
#include "Materials/MaterialExpressionTextureSampleParameterCube.h"
#include "Materials/MaterialExpressionVectorParameter.h"
#include "Materials/MaterialExpressionVertexColor.h"
#include "Materials/MaterialExpressionWorldPosition.h"
#include "Materials/MaterialExpressionVertexNormalWS.h"
#include "Materials/MaterialExpressionObjectPositionWS.h"
#include "Materials/MaterialExpressionTime.h"
#include "Materials/MaterialExpressionTwoSidedSign.h"
#include "Materials/MaterialExpressionFresnel.h"
#include "Materials/MaterialExpressionLightVector.h"
#include "Materials/MaterialExpressionSingleLayerWaterMaterialOutput.h"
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

	/**
	 * Empties an existing material's graph so it can be rebuilt from scratch: its nodes, and what
	 * its outputs (Normal, Pixel Depth Offset, ...) are connected to. Deleting the nodes alone leaves
	 * an output that the new graph doesn't use still holding its old node, which then fails to compile.
	 */
	static void ClearGraph(UMaterial* Material)
	{
		UMaterialEditingLibrary::DeleteAllMaterialExpressions(Material);
		for (int32 Property = 0; Property < MP_MAX; ++Property)
		{
			if (FExpressionInput* Input = Material->GetExpressionInputForProperty(static_cast<EMaterialProperty>(Property)))
			{
				Input->Expression = nullptr;
			}
		}
	}

	static void CreateBaseMaterial(const FString& Name, EBlendMode Blend, UTexture2D* DefaultColor, UTexture2D* DefaultMask, bool bFoliage = false)
	{
		bool bCreated = false;
		UMaterial* Material = FindOrCreateAsset<UMaterial>(TEXT("/Game/Noolith/Materials/") + Name, Name, bCreated);
		Material->PreEditChange(nullptr);
		if (!bCreated)
		{
			ClearGraph(Material);
		}

		Material->BlendMode = Blend;
		// X-Ray draws every surface one-sided: double-sided ones (leaves, fences, girders) were given a
		// mirrored copy of each face when the level or model was built. Drawing those two-sided too
		// puts two faces with opposite normals in the same place, which flicker between lit and dark.
		Material->TwoSided = Blend == BLEND_Translucent;
		Material->bUsedWithStaticLighting = true;
		Material->bUsedWithInstancedStaticMeshes = true;
		Material->bUsedWithSkeletalMesh = true;
		Material->bUsedWithNanite = true; // level meshes imported with noolith.ImportNanite
		if (Blend == BLEND_Translucent)
		{
			Material->TranslucencyLightingMode = TLM_Surface;
		}
		// Leaves (X-Ray's flora shaders): light passes through them, so the face turned from the sun
		// isn't black. X-Ray lights flora with a wrapped response; Unreal's two-sided foliage model
		// does the same job (the mirrored faces stay one-sided, each lit from its front and through
		// its back).
		Material->SetShadingModel(bFoliage ? MSM_TwoSidedFoliage : MSM_DefaultLit);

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

		// Gloss = Bump.r squared, as in X-Ray's sload.h. In X-Ray gloss is the strength of a fixed
		// Phong highlight (roughly exponent 32, i.e. GGX roughness ~0.5), not a roughness map. So it
		// drives both: glossier = stronger, slightly tighter highlight. The ranges are parameters,
		// so they can be tuned on the base material (or per instance) without rebuilding it.
		auto* Gloss = Add<UMaterialExpressionMultiply>(Material, -1000, 450);
		Gloss->A.Connect(OutR, Bump);
		Gloss->B.Connect(OutR, Bump);
		auto Scalar = [&](const TCHAR* Name, float Value, int32 X, int32 Y)
		{
			auto* P = Add<UMaterialExpressionScalarParameter>(Material, X, Y);
			P->ParameterName = Name;
			P->DefaultValue = Value;
			return P;
		};
		auto* RoughMatte = Scalar(TEXT("RoughnessMatte"), 0.6f, -850, 500);   // gloss 0, and no bump map
		auto* RoughGlossy = Scalar(TEXT("RoughnessGlossy"), 0.4f, -850, 560); // gloss 1
		auto* SpecMatte = Scalar(TEXT("SpecularMatte"), 0.2f, -850, 760);
		auto* SpecGlossy = Scalar(TEXT("SpecularGlossy"), 0.5f, -850, 820);
		// (masked = leaves and grass: their normals don't follow the blades, so a highlight there is a
		// sheet of glare against the sun)
		auto* SpecNoBump = Scalar(TEXT("SpecularNoBump"), Blend == BLEND_Masked ? 0.1f : 0.35f, -550, 880);

		auto* RoughFromGloss = Add<UMaterialExpressionLinearInterpolate>(Material, -550, 450);
		RoughFromGloss->A.Connect(0, RoughMatte);
		RoughFromGloss->B.Connect(0, RoughGlossy);
		RoughFromGloss->Alpha.Connect(0, Gloss);
		auto* RoughLerp = Add<UMaterialExpressionLinearInterpolate>(Material, -200, 450);
		RoughLerp->A.Connect(0, RoughMatte);
		RoughLerp->B.Connect(0, RoughFromGloss);
		RoughLerp->Alpha.Connect(0, UseBump);

		auto* SpecFromGloss = Add<UMaterialExpressionLinearInterpolate>(Material, -550, 750);
		SpecFromGloss->A.Connect(0, SpecMatte);
		SpecFromGloss->B.Connect(0, SpecGlossy);
		SpecFromGloss->Alpha.Connect(0, Gloss);
		auto* SpecLerp = Add<UMaterialExpressionLinearInterpolate>(Material, -200, 750);
		SpecLerp->A.Connect(0, SpecNoBump);
		SpecLerp->B.Connect(0, SpecFromGloss);
		SpecLerp->Alpha.Connect(0, UseBump);

		// Two-sided (leaves, grass, fences): Unreal turns the normal round on back faces, which leaves
		// the back of a leaf facing away from the sun and black. Undo that, so both sides are lit alike.
		UMaterialExpression* FinalNormal = NormalLerp;
		if (Material->TwoSided)
		{
			auto* Sign = Add<UMaterialExpressionTwoSidedSign>(Material, -200, 330);
			auto* Unflip = Add<UMaterialExpressionCustom>(Material, -100, 250);
			Unflip->OutputType = CMOT_Float3;
			Unflip->Description = TEXT("BothSidesLit");
			Unflip->Code = TEXT("return float3(N.xy, N.z * S);");
			Unflip->Inputs.Reset();
			FCustomInput& InN = Unflip->Inputs.AddDefaulted_GetRef();
			InN.InputName = TEXT("N");
			InN.Input.Connect(0, NormalLerp);
			FCustomInput& InS = Unflip->Inputs.AddDefaulted_GetRef();
			InS.InputName = TEXT("S");
			InS.Input.Connect(0, Sign);
			FinalNormal = Unflip;
		}

		UMaterialEditorOnlyData* Data = Material->GetEditorOnlyData();
		Data->BaseColor.Connect(OutRGB, Base);
		Data->Normal.Connect(0, FinalNormal);
		Data->Roughness.Connect(0, RoughLerp);
		Data->Specular.Connect(0, SpecLerp);
		if (Blend == BLEND_Masked)
		{
			Data->OpacityMask.Connect(OutA, Base);
		}
		if (bFoliage)
		{
			// What comes through a leaf: its own colour, dimmed (Transmission, 0..1).
			auto* Transmission = Scalar(TEXT("Transmission"), 0.6f, -700, -450);
			auto* Through = Add<UMaterialExpressionMultiply>(Material, -450, -400);
			Through->A.Connect(OutRGB, Base);
			Through->B.Connect(0, Transmission);
			Data->SubsurfaceColor.Connect(0, Through);
		}
		else if (Blend == BLEND_Translucent)
		{
			Data->Opacity.Connect(OutA, Base);
		}

		UMaterialEditingLibrary::RecompileMaterial(Material);
		Material->PostEditChange();
		SaveAsset(Material, bCreated);
	}

	static UMaterial* BeginMaterial(const FString& Name, bool& bOutCreated)
	{
		UMaterial* Material = FindOrCreateAsset<UMaterial>(TEXT("/Game/Noolith/Materials/") + Name, Name, bOutCreated);
		Material->PreEditChange(nullptr);
		if (!bOutCreated)
		{
			ClearGraph(Material);
		}
		return Material;
	}

	static void FinishMaterial(UMaterial* Material, bool bCreated)
	{
		UMaterialEditingLibrary::RecompileMaterial(Material);
		Material->PostEditChange();
		// A material that doesn't compile draws as Unreal's default grid: say why, in the log.
		if (FMaterialResource* Resource = Material->GetMaterialResource(GMaxRHIFeatureLevel))
		{
			Resource->FinishCompilation();
			for (const FString& Error : Resource->GetCompileErrors())
			{
				UE_LOG(LogNoolith, Error, TEXT("%s: %s"), *Material->GetName(), *Error);
			}
		}
		SaveAsset(Material, bCreated);
	}

	struct FCustomIn
	{
		const TCHAR* Name;
		UMaterialExpression* From;
		int32 Output;
	};

	static UMaterialExpressionCustom* AddCustom(UMaterial* Material, const TCHAR* Description, ECustomMaterialOutputType Type,
		const TCHAR* Code, std::initializer_list<FCustomIn> Inputs, int32 X, int32 Y)
	{
		auto* C = Add<UMaterialExpressionCustom>(Material, X, Y);
		C->OutputType = Type;
		C->Description = Description;
		C->Code = Code;
		C->Inputs.Reset();
		for (const FCustomIn& In : Inputs)
		{
			FCustomInput& Input = C->Inputs.AddDefaulted_GetRef();
			Input.InputName = In.Name;
			Input.Input.Connect(In.Output, In.From);
		}
		return C;
	}

	static UMaterialExpressionScalarParameter* AddScalar(UMaterial* Material, const TCHAR* Name, float Value, int32 X, int32 Y)
	{
		auto* P = Add<UMaterialExpressionScalarParameter>(Material, X, Y);
		P->ParameterName = Name;
		P->DefaultValue = Value;
		return P;
	}

	static UTextureCube* CreateDefaultCube(const FString& Name, FColor Color)
	{
		bool bCreated = false;
		UTextureCube* Texture = FindOrCreateAsset<UTextureCube>(TEXT("/Game/Noolith/Textures/") + Name, Name, bCreated);
		Texture->PreEditChange(nullptr);

		TArray<FColor> Pixels;
		Pixels.Init(Color, 4 * 4 * 6);
		Texture->Source.Init(4, 4, 6, 1, TSF_BGRA8, reinterpret_cast<const uint8*>(Pixels.GetData()));
		Texture->SRGB = true;
		Texture->MipGenSettings = TMGS_NoMipmaps;
		Texture->PostEditChange();
		SaveAsset(Texture, bCreated);
		return Texture;
	}

	/**
	 * M_NoolithSky: the game's sky, as X-Ray draws it (sky2.ps): two cube maps blended by the
	 * weather's weight between its hours, times the weather's sky colour. Unlit and marked as sky,
	 * so Unreal's real-time sky light capture picks it up. Parameters (set by the environment):
	 *   SkyA, SkyB (cube), SkyBlend, SkyColor (vector), SkyRotation (radians), SkyIntensity.
	 */
	static void CreateSkyMaterial(UTextureCube* DefaultCube, UTexture2D* DefaultColor)
	{
		const FString Name = TEXT("M_NoolithSky");
		bool bCreated = false;
		UMaterial* Material = FindOrCreateAsset<UMaterial>(TEXT("/Game/Noolith/Materials/") + Name, Name, bCreated);
		Material->PreEditChange(nullptr);
		if (!bCreated)
		{
			ClearGraph(Material);
		}
		Material->SetShadingModel(MSM_Unlit);
		Material->TwoSided = true; // seen from inside the dome
		Material->bIsSky = true;

		// View direction (Unreal: X forward, Y right, Z up) -> X-Ray cube space (x right, y up,
		// z forward), turned by the weather's sky_rotation about the up axis.
		auto* Camera = Add<UMaterialExpressionCameraVectorWS>(Material, -1500, 0);
		auto* Rotation = Add<UMaterialExpressionScalarParameter>(Material, -1500, 100);
		Rotation->ParameterName = TEXT("SkyRotation");
		Rotation->DefaultValue = 0.0f;
		auto* Direction = Add<UMaterialExpressionCustom>(Material, -1250, 50);
		Direction->OutputType = CMOT_Float3;
		Direction->Description = TEXT("XrayCubeDirection");
		Direction->Code = TEXT(
			"float3 d = -V;\n"
			"float3 x = float3(d.y, d.z, d.x);\n"
			"float c = cos(Rot), s = sin(Rot);\n"
			"return float3(c * x.x - s * x.z, x.y, s * x.x + c * x.z);");
		Direction->Inputs.Reset();
		FCustomInput& InputV = Direction->Inputs.AddDefaulted_GetRef();
		InputV.InputName = TEXT("V");
		InputV.Input.Connect(0, Camera);
		FCustomInput& InputRot = Direction->Inputs.AddDefaulted_GetRef();
		InputRot.InputName = TEXT("Rot");
		InputRot.Input.Connect(0, Rotation);

		auto Cube = [&](const TCHAR* ParameterName, int32 Y)
		{
			auto* E = Add<UMaterialExpressionTextureSampleParameterCube>(Material, -900, Y);
			E->ParameterName = ParameterName;
			E->Texture = DefaultCube;
			E->SamplerType = SAMPLERTYPE_Color;
			E->Coordinates.Connect(0, Direction);
			return E;
		};
		auto* SkyA = Cube(TEXT("SkyA"), -100);
		auto* SkyB = Cube(TEXT("SkyB"), 150);
		auto* Blend = Add<UMaterialExpressionScalarParameter>(Material, -900, 400);
		Blend->ParameterName = TEXT("SkyBlend");
		Blend->DefaultValue = 0.0f;
		auto* Mix = Add<UMaterialExpressionLinearInterpolate>(Material, -600, 50);
		Mix->A.Connect(OutRGB, SkyA);
		Mix->B.Connect(OutRGB, SkyB);
		Mix->Alpha.Connect(0, Blend);

		auto* Color = Add<UMaterialExpressionVectorParameter>(Material, -600, 250);
		Color->ParameterName = TEXT("SkyColor");
		Color->DefaultValue = FLinearColor::White;
		auto* Tinted = Add<UMaterialExpressionMultiply>(Material, -400, 100);
		Tinted->A.Connect(0, Mix);
		Tinted->B.Connect(0, Color);
		auto* Intensity = Add<UMaterialExpressionScalarParameter>(Material, -400, 300);
		Intensity->ParameterName = TEXT("SkyIntensity");
		Intensity->DefaultValue = 1.0f;
		auto* Final = Add<UMaterialExpressionMultiply>(Material, -200, 150);
		Final->A.Connect(0, Tinted);
		Final->B.Connect(0, Intensity);

		// Clouds (clouds.vs / clouds.ps): the clouds texture of the two hours, each sampled at two scales
		// scrolling with the wind, times clouds_color, blended over the sky; cover fades towards the
		// horizon as on X-Ray's flattened cloud dome (scaled 10 x 0.4 x 10, alpha x dome height^25).
		auto* Time = Add<UMaterialExpressionTime>(Material, -1500, 700);
		const TCHAR* DomePoint =
			TEXT("float3 d = -V;\n")
			TEXT("float3 x = float3(d.y, d.z, d.x);\n")
			TEXT("float3 p = normalize(float3(x.x / 10.0, max(x.y, 0.0) / 0.4, x.z / 10.0));\n");
		auto* UV0 = AddCustom(Material, TEXT("XrayCloudsUV0"), CMOT_Float2,
			*(FString(DomePoint) + TEXT("return p.xz * 0.7 + float2(-0.7071068, 0.7071068) * (T * 0.1) * 0.1;")),
			{{TEXT("V"), Camera, 0}, {TEXT("T"), Time, 0}}, -1250, 600);
		auto* UV1 = AddCustom(Material, TEXT("XrayCloudsUV1"), CMOT_Float2,
			*(FString(DomePoint) + TEXT("return p.xz * 2.8 + float2(-0.9238795, 0.3826834) * (T * 0.1) * 0.05;")),
			{{TEXT("V"), Camera, 0}, {TEXT("T"), Time, 0}}, -1250, 800);
		auto Clouds = [&](const TCHAR* ParameterName, UMaterialExpression* Coordinates, int32 Y)
		{
			auto* E = AddTexture(Material, ParameterName, DefaultColor, SAMPLERTYPE_Color, -950, Y);
			E->Coordinates.Connect(0, Coordinates);
			return E;
		};
		auto* A0 = Clouds(TEXT("CloudsA"), UV0, 550);
		auto* A1 = Clouds(TEXT("CloudsA"), UV1, 750);
		auto* B0 = Clouds(TEXT("CloudsB"), UV0, 950);
		auto* B1 = Clouds(TEXT("CloudsB"), UV1, 1150);
		auto* CloudsBlend = AddScalar(Material, TEXT("CloudsBlend"), 0.0f, -950, 1350);
		auto* CloudsColor = Add<UMaterialExpressionVectorParameter>(Material, -950, 1450);
		CloudsColor->ParameterName = TEXT("CloudsColor");
		CloudsColor->DefaultValue = FLinearColor(0, 0, 0, 0);
		constexpr int32 OutRGBA = 5;
		auto* WithClouds = AddCustom(Material, TEXT("XrayClouds"), CMOT_Float3,
			*(FString(DomePoint) + TEXT(
				"float4 m = float4(C, CA) * lerp(A0 + A1, B0 + B1, Blend);\n"
				"float a = saturate(m.a * pow(p.y, 25.0) * step(0.0, x.y));\n"
				"return lerp(Sky, pow(saturate(m.rgb), 2.2) * I, a);")),
			{{TEXT("V"), Camera, 0}, {TEXT("Sky"), Final, 0}, {TEXT("A0"), A0, OutRGBA}, {TEXT("A1"), A1, OutRGBA},
				{TEXT("B0"), B0, OutRGBA}, {TEXT("B1"), B1, OutRGBA}, {TEXT("Blend"), CloudsBlend, 0},
				{TEXT("C"), CloudsColor, 0}, {TEXT("CA"), CloudsColor, 4}, {TEXT("I"), Intensity, 0}}, -400, 600);

		Material->GetEditorOnlyData()->EmissiveColor.Connect(0, WithClouds);
		UMaterialEditingLibrary::RecompileMaterial(Material);
		Material->PostEditChange();
		SaveAsset(Material, bCreated);
	}

	/**
	 * M_NoolithTerrain: X-Ray's terrain (Blender_BmmD + its "impl" shaders): the base colour map
	 * times four detail textures blended by the terrain mask's R, G, B, A channels, doubled
	 * (colour = 2 x base x detail, in gamma space as the game computes it), with the details' bump
	 * maps blended the same way. Details repeat DetailScale times across the base texture. On steep
	 * ground the details are projected from the sides as well (triplanar), so they don't stretch.
	 * Parameters: Base, Mask, DetailR/G/B/A, DetailBumpR/G/B/A, DetailScale, UseDetailBump,
	 * TerrainUVPerCm (the base texture's scale, set by the level; 0 = top projection only),
	 * RoughnessMatte, SpecularNoBump (set by the shininess settings).
	 */
	static void CreateTerrainMaterial(UTexture2D* DefaultColor, UTexture2D* DefaultMask)
	{
		const FString Name = TEXT("M_NoolithTerrain");
		bool bCreated = false;
		UMaterial* Material = FindOrCreateAsset<UMaterial>(TEXT("/Game/Noolith/Materials/") + Name, Name, bCreated);
		Material->PreEditChange(nullptr);
		if (!bCreated)
		{
			ClearGraph(Material);
		}
		Material->BlendMode = BLEND_Opaque;
		Material->bUsedWithStaticLighting = true;
		Material->bUsedWithInstancedStaticMeshes = true;
		Material->bUsedWithNanite = true;

		auto* UV = Add<UMaterialExpressionTextureCoordinate>(Material, -2600, 0);
		auto* Scale = Add<UMaterialExpressionScalarParameter>(Material, -2600, 150);
		Scale->ParameterName = TEXT("DetailScale");
		Scale->DefaultValue = 64.0f;
		auto* DetailUV = Add<UMaterialExpressionMultiply>(Material, -2400, 100);
		DetailUV->A.Connect(0, UV);
		DetailUV->B.Connect(0, Scale);

		// Triplanar: on steep ground the details are also projected from the sides (X and Y), so a
		// slope doesn't stretch them. The top projection is the game's own mapping; TerrainUVPerCm
		// (set at runtime from the terrain's vertices, 0 = top only) gives the sides the same scale.
		auto* UVPerCm = Add<UMaterialExpressionScalarParameter>(Material, -2600, 300);
		UVPerCm->ParameterName = TEXT("TerrainUVPerCm");
		UVPerCm->DefaultValue = 0.0f;
		auto* World = Add<UMaterialExpressionWorldPosition>(Material, -2600, 400);
		auto* VertexNormal = Add<UMaterialExpressionVertexNormalWS>(Material, -2600, 500);
		auto* SideX = AddCustom(Material, TEXT("TerrainUVSideX"), CMOT_Float2,
			TEXT("float s = N.x >= 0 ? 1 : -1; return float2(WP.y * s, -WP.z) * K * D;"),
			{{TEXT("WP"), World, 0}, {TEXT("N"), VertexNormal, 0}, {TEXT("K"), UVPerCm, 0}, {TEXT("D"), Scale, 0}}, -2300, 300);
		auto* SideY = AddCustom(Material, TEXT("TerrainUVSideY"), CMOT_Float2,
			TEXT("float s = N.y >= 0 ? 1 : -1; return float2(-WP.x * s, -WP.z) * K * D;"),
			{{TEXT("WP"), World, 0}, {TEXT("N"), VertexNormal, 0}, {TEXT("K"), UVPerCm, 0}, {TEXT("D"), Scale, 0}}, -2300, 400);
		auto* Weights = AddCustom(Material, TEXT("TerrainTriplanarWeights"), CMOT_Float3,
			TEXT("if (K <= 0) return float3(0, 0, 1);\n"
				 "float3 w = pow(abs(N), 6.0); // x, y: the sides; z: the game's top-down mapping\n"
				 "return w / max(w.x + w.y + w.z, 1e-4);"),
			{{TEXT("N"), VertexNormal, 0}, {TEXT("K"), UVPerCm, 0}}, -2300, 500);

		auto Sample = [&](const TCHAR* ParameterName, UTexture2D* Default, EMaterialSamplerType Sampler, UMaterialExpression* Coordinates, int32 X, int32 Y)
		{
			auto* E = AddTexture(Material, ParameterName, Default, Sampler, X, Y);
			E->Coordinates.Connect(0, Coordinates);
			E->SamplerSource = SSM_Wrap_WorldGroupSettings; // shared samplers: 26 samples of 10 textures
			return E;
		};
		auto* Base = Sample(TEXT("Base"), DefaultColor, SAMPLERTYPE_Color, UV, -1500, -600);
		auto* Mask = Sample(TEXT("Mask"), DefaultMask, SAMPLERTYPE_Masks, UV, -1500, -350);
		static const TCHAR* Channels[4] = {TEXT("R"), TEXT("G"), TEXT("B"), TEXT("A")};
		static const TCHAR* Planes[3] = {TEXT("T"), TEXT("X"), TEXT("Y")};
		UMaterialExpression* PlaneUV[3] = {DetailUV, SideX, SideY};
		UMaterialExpressionTextureSampleParameter2D* Detail[3][4];
		UMaterialExpressionTextureSampleParameter2D* DetailBump[3][4];
		for (int32 p = 0; p < 3; ++p)
		{
			for (int32 c = 0; c < 4; ++c)
			{
				Detail[p][c] = Sample(*FString::Printf(TEXT("Detail%s"), Channels[c]), DefaultColor, SAMPLERTYPE_Color, PlaneUV[p], -1800 + p * 150, -100 + c * 250);
				DetailBump[p][c] = Sample(*FString::Printf(TEXT("DetailBump%s"), Channels[c]), DefaultMask, SAMPLERTYPE_Masks, PlaneUV[p], -1800 + p * 150, 900 + c * 250);
			}
		}

		auto AddInput = [](UMaterialExpressionCustom* Custom, const FString& InputName, UMaterialExpression* From, int32 Output)
		{
			FCustomInput& Input = Custom->Inputs.AddDefaulted_GetRef();
			Input.InputName = FName(*InputName);
			Input.Input.Connect(Output, From);
		};
		constexpr int32 OutRGBA = 5;

		auto* Colour = Add<UMaterialExpressionCustom>(Material, -900, 0);
		Colour->OutputType = CMOT_Float3;
		Colour->Description = TEXT("XrayTerrainColour");
		Colour->Code = TEXT(
			"float4 m = Mask / max(dot(Mask, 1), 0.0001);\n"
			"float3 g = 1.0 / 2.2;\n"
			"float3 R = pow(max(RT, 0), g) * W.z + pow(max(RX, 0), g) * W.x + pow(max(RY, 0), g) * W.y;\n"
			"float3 G = pow(max(GT, 0), g) * W.z + pow(max(GX, 0), g) * W.x + pow(max(GY, 0), g) * W.y;\n"
			"float3 B = pow(max(BT, 0), g) * W.z + pow(max(BX, 0), g) * W.x + pow(max(BY, 0), g) * W.y;\n"
			"float3 A = pow(max(AT, 0), g) * W.z + pow(max(AX, 0), g) * W.x + pow(max(AY, 0), g) * W.y;\n"
			"float3 d = R * m.r + G * m.g + B * m.b + A * m.a;\n"
			"float3 c = 2.0 * pow(max(Base, 0), g) * d;\n"
			"return pow(saturate(c), 2.2);");
		Colour->Inputs.Reset();
		AddInput(Colour, TEXT("Base"), Base, OutRGB);
		AddInput(Colour, TEXT("Mask"), Mask, OutRGBA);
		AddInput(Colour, TEXT("W"), Weights, 0);
		for (int32 p = 0; p < 3; ++p)
		{
			for (int32 c = 0; c < 4; ++c)
			{
				AddInput(Colour, FString(Channels[c]) + Planes[p], Detail[p][c], OutRGB);
			}
		}

		// Normals: the top projection's bump is in the mesh's tangent space, as before; the sides'
		// are built on the plane they're projected onto; all blended in world space.
		auto* UseBump = Add<UMaterialExpressionScalarParameter>(Material, -1200, 1900);
		UseBump->ParameterName = TEXT("UseDetailBump");
		UseBump->DefaultValue = 1.0f;
		auto MaskedBump = [&](int32 p, int32 Y)
		{
			auto* N = Add<UMaterialExpressionCustom>(Material, -1100, Y);
			N->OutputType = CMOT_Float3;
			N->Description = *FString::Printf(TEXT("XrayTerrainBump%s"), Planes[p]);
			N->Code = TEXT(
				"float4 m = Mask / max(dot(Mask, 1), 0.0001);\n"
				"float3 n = (NR.agb * 2 - 1) * m.r + (NG.agb * 2 - 1) * m.g + (NB.agb * 2 - 1) * m.b + (NA.agb * 2 - 1) * m.a;\n"
				"n = normalize(n + float3(0, 0, 0.0001));\n"
				"return normalize(lerp(float3(0, 0, 1), n, UseBump));");
			N->Inputs.Reset();
			AddInput(N, TEXT("Mask"), Mask, OutRGBA);
			AddInput(N, TEXT("NR"), DetailBump[p][0], OutRGBA);
			AddInput(N, TEXT("NG"), DetailBump[p][1], OutRGBA);
			AddInput(N, TEXT("NB"), DetailBump[p][2], OutRGBA);
			AddInput(N, TEXT("NA"), DetailBump[p][3], OutRGBA);
			AddInput(N, TEXT("UseBump"), UseBump, 0);
			return N;
		};
		auto* BumpTop = MaskedBump(0, 900);
		auto* BumpX = MaskedBump(1, 1100);
		auto* BumpY = MaskedBump(2, 1300);
		auto* TopWorld = Add<UMaterialExpressionTransform>(Material, -800, 900);
		TopWorld->TransformSourceType = TRANSFORMSOURCE_Tangent;
		TopWorld->TransformType = TRANSFORM_World;
		TopWorld->Input.Connect(0, BumpTop);
		auto* Normal = AddCustom(Material, TEXT("XrayTerrainNormal"), CMOT_Float3,
			TEXT("float3 n = normalize(N);\n"
				 "float sx = n.x >= 0 ? 1 : -1, sy = n.y >= 0 ? 1 : -1;\n"
				 "// side planes: u along the plane's tangent, v down (as their texture coordinates)\n"
				 "float3 nx = n + float3(0, sx, 0) * X.x + float3(0, 0, -1) * X.y;\n"
				 "float3 ny = n + float3(-sy, 0, 0) * Y.x + float3(0, 0, -1) * Y.y;\n"
				 "return normalize(normalize(T) * W.z + normalize(nx) * W.x + normalize(ny) * W.y);"),
			{{TEXT("N"), VertexNormal, 0}, {TEXT("T"), TopWorld, 0}, {TEXT("X"), BumpX, 0}, {TEXT("Y"), BumpY, 0}, {TEXT("W"), Weights, 0}}, -550, 1000);
		Material->bTangentSpaceNormal = false;

		auto* Rough = Add<UMaterialExpressionScalarParameter>(Material, -400, 400);
		Rough->ParameterName = TEXT("RoughnessMatte");
		Rough->DefaultValue = 1.0f;
		auto* Spec = Add<UMaterialExpressionScalarParameter>(Material, -400, 500);
		Spec->ParameterName = TEXT("SpecularNoBump");
		Spec->DefaultValue = 0.0f;

		UMaterialEditorOnlyData* Data = Material->GetEditorOnlyData();
		Data->BaseColor.Connect(0, Colour);
		Data->Normal.Connect(0, Normal);
		Data->Roughness.Connect(0, Rough);
		Data->Specular.Connect(0, Spec);

		UMaterialEditingLibrary::RecompileMaterial(Material);
		Material->PostEditChange();
		SaveAsset(Material, bCreated);
	}

	/**
	 * M_NoolithGrass: detail objects (level.details). Masked, two-sided, swaying in the wind like the
	 * game's detail shader: the higher above the instance's base, the more it moves.
	 * Parameters: Base (texture), Sway (0 = still, for objects flagged not to wave).
	 */
	static void CreateGrassMaterial(UTexture2D* DefaultColor)
	{
		bool bCreated = false;
		UMaterial* Material = BeginMaterial(TEXT("M_NoolithGrass"), bCreated);
		Material->BlendMode = BLEND_Masked;
		Material->TwoSided = true;
		Material->bUsedWithInstancedStaticMeshes = true;
		auto* Base = AddTexture(Material, TEXT("Base"), DefaultColor, SAMPLERTYPE_Color, -700, -200);
		auto* World = Add<UMaterialExpressionWorldPosition>(Material, -900, 300);
		auto* Object = Add<UMaterialExpressionObjectPositionWS>(Material, -900, 400);
		auto* Time = Add<UMaterialExpressionTime>(Material, -900, 500);
		auto* Sway = AddScalar(Material, TEXT("Sway"), 1.0f, -900, 600);
		auto* Wind = AddCustom(Material, TEXT("GrassSway"), CMOT_Float3,
			TEXT("float h = max(WP.z - OP.z, 0.0);\n"
				 "float ph = dot(OP.xy, float2(0.013, 0.017));\n"
				 "float2 s = float2(sin(T * 1.9 + ph), sin(T * 1.3 + ph * 1.7)) * (0.035 * h * Sway);\n"
				 "return float3(s, 0);"),
			{{TEXT("WP"), World, 0}, {TEXT("OP"), Object, 0}, {TEXT("T"), Time, 0}, {TEXT("Sway"), Sway, 0}}, -600, 400);
		// X-Ray lights detail objects without any highlight (their normal points up, not along the
		// blade, so a highlight turns whole fields white when looking towards the sun).
		auto* Rough = AddScalar(Material, TEXT("Roughness"), 1.0f, -400, 100);
		auto* Spec = AddScalar(Material, TEXT("Specular"), 0.0f, -400, 200);
		// Lit like the ground it grows from on both sides (Unreal would flip the back face's normal).
		auto* Sign = Add<UMaterialExpressionTwoSidedSign>(Material, -600, 0);
		auto* Up = AddCustom(Material, TEXT("GrassNormal"), CMOT_Float3, TEXT("return float3(0, 0, S);"), {{TEXT("S"), Sign, 0}}, -400, 0);
		UMaterialEditorOnlyData* Data = Material->GetEditorOnlyData();
		Data->BaseColor.Connect(OutRGB, Base);
		Data->Normal.Connect(0, Up);
		Data->OpacityMask.Connect(OutA, Base);
		Data->Roughness.Connect(0, Rough);
		Data->Specular.Connect(0, Spec);
		Data->WorldPositionOffset.Connect(0, Wind);
		FinishMaterial(Material, bCreated);
	}

	/**
	 * M_NoolithWater: X-Ray's "effects\water" surfaces, as Unreal's single layer water: an opaque
	 * surface that receives shadows (and so shows the shadows on the bottom through it), reflects the
	 * sky and sun, and colours what's behind it by how much water the light passes through
	 * (absorption and scattering per metre), so the shallows are clear and the deep water murky.
	 * The surface is a sum of 8 wind waves of different lengths (12 m down to about 1.2 m) and
	 * directions, each moving at the speed real water waves of that length move times WaveSpeed,
 * broken into calmer and rougher patches that drift; nothing repeats.
	 * The waves longer than GeometryWaves (m) really move the surface (world position offset; the
	 * level rebuilds its water as a fine grid for this, noolith.WaterDetail), so shadows, reflections
	 * and the shoreline follow them; the shorter ones only bend the light (normals). The bottom is
	 * seen through it, bent by the waves, with its own shadows.
	 * Like real water: reflects about 2% looking straight down and nearly everything at a grazing
	 * angle (specular 0.255 = 0.02 at normal incidence, Fresnel), smooth (roughness 0.04).
	 * Parameters: Base, WaterColour, Absorption, Scattering (1/m), Ripples (1), WaveSpeed (0.5),
	 * SurfaceDisplacement (0: how much of the waves' height moves the surface; off, the waves only bend the light), GeometryWaves (2 m),
	 * Roughness (0.04), Specular (0.255), Flow (unused, kept for older instances). (Single layer
	 * water refracts by itself, from the normal: it has no refraction input.)
	 * Level water is drawn by its own component that casts no shadow (ANoolithLevelActor).
	 */
	static void CreateWaterMaterial(UTexture2D* DefaultColor)
	{
		bool bCreated = false;
		UMaterial* Material = BeginMaterial(TEXT("M_NoolithWater"), bCreated);
		Material->BlendMode = BLEND_Opaque;
		Material->SetShadingModel(MSM_SingleLayerWater);
		Material->bUsedWithStaticLighting = true;
		Material->bUsedWithInstancedStaticMeshes = true;
		Material->bTangentSpaceNormal = false; // the waves are computed in world space
		AddTexture(Material, TEXT("Base"), DefaultColor, SAMPLERTYPE_Color, -1000, -300); // set at runtime; unused
		AddScalar(Material, TEXT("Flow"), 0.01f, -1500, -50);
		auto* Time = Add<UMaterialExpressionTime>(Material, -1500, -150);
		auto* World = Add<UMaterialExpressionWorldPosition>(Material, -1500, 150);
		auto* Ripples = AddScalar(Material, TEXT("Ripples"), 1.0f, -1500, 250);
		auto* Speed = AddScalar(Material, TEXT("WaveSpeed"), 0.5f, -1500, 300);
		auto* PixelDepth = Add<UMaterialExpressionPixelDepth>(Material, -1500, 350);

		auto* Normal = AddCustom(Material, TEXT("WaterWaves"), CMOT_Float3,
			TEXT("float2 p = WP.xy * 0.01; // metres\n"
				 "float t = T * S;\n"
				 "// calmer and rougher patches drifting with the wind\n"
				 "float patch = 0.6 + 0.4 * sin(dot(p, float2(0.031, 0.017)) * 6.2832 + t * 0.05) * sin(dot(p, float2(-0.013, 0.023)) * 6.2832 - t * 0.04);\n"
				 "float2 g = 0;\n"
				 "float len = 12.0;\n"
				 "for (int i = 0; i < 8; i++)\n"
				 "{\n"
				 "    float ang = 0.35 + i * 2.39996; // golden angle: directions never line up\n"
				 "    float2 d = normalize(float2(cos(ang), sin(ang)) + float2(0.9, 0.35)); // mostly along the wind\n"
				 "    float k = 6.2832 / len;\n"
				 "    float w = sqrt(9.81 * k);          // deep water: longer waves are faster\n"
				 "    float a = 0.02 * len;              // height in proportion to length\n"
				 "    g += d * (a * k * cos(dot(d, p) * k - w * t + i * 1.618));\n"
				 "    len *= 0.72;\n"
				 "}\n"
				 "// far away the waves blur together into a calmer surface\n"
				 "float fade = lerp(0.35, 1.0, saturate(1.0 - PD / 10000.0));\n"
				 "g *= 0.35 * R * patch * fade;\n"
				 "return normalize(float3(-g.x, -g.y, 1.0));"),
			{{TEXT("WP"), World, 0}, {TEXT("T"), Time, 0}, {TEXT("S"), Speed, 0}, {TEXT("R"), Ripples, 0}, {TEXT("PD"), PixelDepth, 0}}, -1000, 150);

		// The longer waves' height moves the surface itself (cm, up), fading out in the distance.
		auto* CameraPos = Add<UMaterialExpressionCameraPositionWS>(Material, -1500, 450);
		// 0: the surface stays flat and only the light bends (the moving surface showed the bottom
		// through the troughs near the shore); raise it on an instance to move the surface again.
		auto* Displacement = AddScalar(Material, TEXT("SurfaceDisplacement"), 0.0f, -1500, 550);
		auto* GeometryWaves = AddScalar(Material, TEXT("GeometryWaves"), 2.0f, -1500, 600);
		auto* Offset = AddCustom(Material, TEXT("WaterWaveOffset"), CMOT_Float3,
			TEXT("float2 p = WP.xy * 0.01;\n"
				 "float t = T * S;\n"
				 "float patch = 0.6 + 0.4 * sin(dot(p, float2(0.031, 0.017)) * 6.2832 + t * 0.05) * sin(dot(p, float2(-0.013, 0.023)) * 6.2832 - t * 0.04);\n"
				 "float h = 0;\n"
				 "float len = 12.0;\n"
				 "for (int i = 0; i < 8; i++)\n"
				 "{\n"
				 "    float ang = 0.35 + i * 2.39996;\n"
				 "    float2 d = normalize(float2(cos(ang), sin(ang)) + float2(0.9, 0.35));\n"
				 "    float k = 6.2832 / len;\n"
				 "    float w = sqrt(9.81 * k);\n"
				 "    float a = 0.02 * len;\n"
				 "    if (len >= M) h += a * sin(dot(d, p) * k - w * t + i * 1.618);\n"
				 "    len *= 0.72;\n"
				 "}\n"
				 "float fade = saturate(1.0 - length(WP - C) / 15000.0);\n"
				 "return float3(0, 0, h * 0.35 * R * patch * fade * D * 100.0);"),
			{{TEXT("WP"), World, 0}, {TEXT("T"), Time, 0}, {TEXT("S"), Speed, 0}, {TEXT("R"), Ripples, 0}, {TEXT("C"), CameraPos, 0},
				{TEXT("D"), Displacement, 0}, {TEXT("M"), GeometryWaves, 0}}, -1000, 400);
		Material->MaxWorldPositionOffsetDisplacement = 100.0f; // cm: the waves' bounds

		auto Vector = [&](const TCHAR* Name, const FLinearColor& Value, int32 Y)
		{
			auto* V = Add<UMaterialExpressionVectorParameter>(Material, -700, Y);
			V->ParameterName = Name;
			V->DefaultValue = Value;
			return V;
		};
		auto* Colour = Vector(TEXT("WaterColour"), FLinearColor(0.015f, 0.035f, 0.03f), -200);
		// Zaton's swampy rivers: red goes first, then blue; a greenish-brown murk.
		// (clear enough to see the bottom a few metres down)
		auto* Absorption = Vector(TEXT("Absorption"), FLinearColor(0.45f, 0.16f, 0.3f), 500);
		auto* Scattering = Vector(TEXT("Scattering"), FLinearColor(0.02f, 0.03f, 0.025f), 600);
		auto* PhaseG = AddScalar(Material, TEXT("PhaseG"), 0.2f, -700, 700);
		auto* Behind = AddScalar(Material, TEXT("ColourScaleBehindWater"), 1.0f, -700, 800);
		auto* SurfaceOpacity = AddScalar(Material, TEXT("SurfaceOpacity"), 0.0f, -450, 300);
		auto* Rough = AddScalar(Material, TEXT("Roughness"), 0.04f, -450, 100);
		auto* Spec = AddScalar(Material, TEXT("Specular"), 0.255f, -450, 200);
		auto* Out = Add<UMaterialExpressionSingleLayerWaterMaterialOutput>(Material, -200, 600);
		Out->ScatteringCoefficients.Connect(0, Scattering);
		Out->AbsorptionCoefficients.Connect(0, Absorption);
		Out->PhaseG.Connect(0, PhaseG);
		Out->ColorScaleBehindWater.Connect(0, Behind);

		UMaterialEditorOnlyData* Data = Material->GetEditorOnlyData();
		Data->BaseColor.Connect(0, Colour);
		Data->Normal.Connect(0, Normal);
		Data->Roughness.Connect(0, Rough);
		Data->Specular.Connect(0, Spec);
		Data->Opacity.Connect(0, SurfaceOpacity);
		Data->WorldPositionOffset.Connect(0, Offset);
		FinishMaterial(Material, bCreated);
	}

	/**
	 * M_NoolithHidden: draws nothing and casts no shadow (masked, nothing kept). Put on the water
	 * sections of level cells, whose water is drawn by a separate component.
	 */
	static void CreateHiddenMaterial()
	{
		bool bCreated = false;
		UMaterial* Material = BeginMaterial(TEXT("M_NoolithHidden"), bCreated);
		Material->BlendMode = BLEND_Masked;
		Material->SetShadingModel(MSM_Unlit);
		Material->bUsedWithStaticLighting = true;
		Material->bUsedWithInstancedStaticMeshes = true;
		Material->bUsedWithNanite = true;
		auto* Zero = Add<UMaterialExpressionConstant>(Material, -300, 0);
		Zero->R = 0.0f;
		Material->GetEditorOnlyData()->OpacityMask.Connect(0, Zero);
		FinishMaterial(Material, bCreated);
	}

	/**
	 * M_NoolithGlass: windows, bottles, lenses. Translucent with per-pixel lighting (sharp reflections),
	 * the texture's alpha as coverage. Parameters: Base, GlassOpacity (1 = as the texture).
	 */
	static void CreateGlassMaterial(UTexture2D* DefaultColor)
	{
		bool bCreated = false;
		UMaterial* Material = BeginMaterial(TEXT("M_NoolithGlass"), bCreated);
		Material->BlendMode = BLEND_Translucent;
		Material->TwoSided = true;
		Material->TranslucencyLightingMode = TLM_SurfacePerPixelLighting;
		Material->bUsedWithStaticLighting = true;
		Material->bUsedWithInstancedStaticMeshes = true;
		Material->bUsedWithSkeletalMesh = true;
		auto* Base = AddTexture(Material, TEXT("Base"), DefaultColor, SAMPLERTYPE_Color, -800, -200);
		auto* Scale = AddScalar(Material, TEXT("GlassOpacity"), 1.0f, -800, 200);
		auto* Fresnel = Add<UMaterialExpressionFresnel>(Material, -800, 300);
		auto* Alpha = AddCustom(Material, TEXT("GlassOpacity"), CMOT_Float1, TEXT("return saturate(clamp(A, 0.08, 0.92) * S + F * 0.25);"),
			{{TEXT("A"), Base, OutA}, {TEXT("S"), Scale, 0}, {TEXT("F"), Fresnel, 0}}, -500, 250);
		auto* Rough = AddScalar(Material, TEXT("Roughness"), 0.05f, -500, 50);
		auto* Spec = AddScalar(Material, TEXT("Specular"), 1.0f, -500, 120);
		UMaterialEditorOnlyData* Data = Material->GetEditorOnlyData();
		Data->BaseColor.Connect(OutRGB, Base);
		Data->Roughness.Connect(0, Rough);
		Data->Specular.Connect(0, Spec);
		Data->Opacity.Connect(0, Alpha);
		FinishMaterial(Material, bCreated);
	}

	/**
	 * M_NoolithParticle (alpha blended) and M_NoolithParticleAdd (additive): X-Ray particle sprites.
	 * Unlit, two-sided; colour = texture x vertex colour (the particle's colour and alpha).
	 * Parameters: Base; on the additive one UseAlpha (0 = "particles\add", 1 = "particles\alpha_add").
	 */
	static void CreateParticleMaterial(UTexture2D* DefaultColor, bool bAdditive)
	{
		bool bCreated = false;
		UMaterial* Material = BeginMaterial(bAdditive ? TEXT("M_NoolithParticleAdd") : TEXT("M_NoolithParticle"), bCreated);
		Material->BlendMode = bAdditive ? BLEND_Additive : BLEND_Translucent;
		Material->SetShadingModel(MSM_Unlit);
		Material->TwoSided = true;
		auto* Base = AddTexture(Material, TEXT("Base"), DefaultColor, SAMPLERTYPE_Color, -800, -200);
		auto* Vertex = Add<UMaterialExpressionVertexColor>(Material, -800, 200);
		UMaterialEditorOnlyData* Data = Material->GetEditorOnlyData();
		if (bAdditive)
		{
			auto* UseAlpha = AddScalar(Material, TEXT("UseAlpha"), 0.0f, -800, 400);
			auto* Colour = AddCustom(Material, TEXT("ParticleAdd"), CMOT_Float3,
				TEXT("return T.rgb * V * lerp(1.0, T.a * VA, UseAlpha);"),
				{{TEXT("T"), Base, 5}, {TEXT("V"), Vertex, 0}, {TEXT("VA"), Vertex, 4}, {TEXT("UseAlpha"), UseAlpha, 0}}, -500, 0);
			Data->EmissiveColor.Connect(0, Colour);
		}
		else
		{
			auto* Colour = AddCustom(Material, TEXT("ParticleColour"), CMOT_Float3, TEXT("return T.rgb * V;"),
				{{TEXT("T"), Base, 5}, {TEXT("V"), Vertex, 0}}, -500, -50);
			auto* Alpha = AddCustom(Material, TEXT("ParticleAlpha"), CMOT_Float1, TEXT("return saturate(T.a * VA);"),
				{{TEXT("T"), Base, 5}, {TEXT("VA"), Vertex, 4}}, -500, 100);
			Data->EmissiveColor.Connect(0, Colour);
			Data->Opacity.Connect(0, Alpha);
		}
		FinishMaterial(Material, bCreated);
	}

	/**
	 * M_NoolithGpuParticle (alpha blended) and M_NoolithGpuParticleAdd (additive): the sprites of the
	 * particles simulated on the graphics card (Shaders/NoolithParticles.usf). The mesh is one quad
	 * per particle slot (UNoolithParticleSubsystem::GetQuadMesh: corner in UV0.x, slot in UV0.y +
	 * 1024 * UV1.x); the vertex shader reads the slot's render data (Data, 6 texels per slot: position
	 * and alignment, colour, half sizes and rotation, axis T, frame UVs, axis R) and places the corner
	 * as CParticleEffect::ParticleRenderStream / FillSprite does. Unlit, two-sided.
	 * Parameters: Base, Data (the render target), SlotBase; on the additive one UseAlpha.
	 */
	static void CreateGpuParticleMaterial(UTexture2D* DefaultColor, UTexture2D* DefaultMask, bool bAdditive)
	{
		bool bCreated = false;
		UMaterial* Material = BeginMaterial(bAdditive ? TEXT("M_NoolithGpuParticleAdd") : TEXT("M_NoolithGpuParticle"), bCreated);
		Material->BlendMode = bAdditive ? BLEND_Additive : BLEND_Translucent;
		Material->SetShadingModel(MSM_Unlit);
		Material->TwoSided = true;
		Material->NumCustomizedUVs = 3;

		auto* Data = Add<UMaterialExpressionTextureObjectParameter>(Material, -1800, -400);
		Data->ParameterName = TEXT("Data");
		Data->Texture = DefaultMask;
		Data->SamplerType = SAMPLERTYPE_Masks;
		auto* SlotBase = AddScalar(Material, TEXT("SlotBase"), 0.0f, -1800, -250);
		auto* MeshUV0 = Add<UMaterialExpressionTextureCoordinate>(Material, -1800, -150);
		MeshUV0->CoordinateIndex = 0;
		auto* MeshUV1 = Add<UMaterialExpressionTextureCoordinate>(Material, -1800, -50);
		MeshUV1->CoordinateIndex = 1;
		auto* WorldPos = Add<UMaterialExpressionWorldPosition>(Material, -1800, 50);
		WorldPos->WorldPositionShaderOffset = WPT_ExcludeAllShaderOffsets;
		// The camera's axes in the world: view space x right, y up, z forward.
		auto CameraAxis = [&](float X, float Y, float Z, int32 PosY) {
			auto* V = Add<UMaterialExpressionConstant3Vector>(Material, -2100, PosY);
			V->Constant = FLinearColor(X, Y, Z);
			auto* T = Add<UMaterialExpressionTransform>(Material, -1800, PosY);
			T->TransformSourceType = TRANSFORMSOURCE_View;
			T->TransformType = TRANSFORM_World;
			T->Input.Connect(0, V);
			return T;
		};
		auto* CamRight = CameraAxis(1, 0, 0, 150);
		auto* CamUp = CameraAxis(0, 1, 0, 250);
		auto* CamFwd = CameraAxis(0, 0, 1, 350);

		// The slot (Idx: its first texel) and the corner of this vertex.
		static const TCHAR* Slot =
			TEXT("uint Quad = (uint)(UV1.x + 0.5) * 1024u + (uint)(UV0.y + 0.5);\n")
			TEXT("uint Corner = (uint)(UV0.x + 0.5);\n")
			TEXT("uint Idx = ((uint)(SlotBase + 0.5) + Quad) * 6u;\n");
		const FString SpriteCode = FString(Slot) + TEXT(
			"float4 P = Data.Load(int3(Idx % 4096u, Idx / 4096u, 0));\n"
			"if (P.w < -0.5) return float3(0, 0, 0); // no particle: every corner to one point\n"
			"float4 S = Data.Load(int3((Idx + 2u) % 4096u, (Idx + 2u) / 4096u, 0)); // half sizes (cm), sin, cos\n"
			"float3 Tv = CamUp, Rv = CamRight; // facing the camera\n"
			"if (P.w > 0.5)\n"
			"{\n"
			"    Tv = Data.Load(int3((Idx + 3u) % 4096u, (Idx + 3u) / 4096u, 0)).xyz;\n"
			"    if (P.w < 1.5) { Rv = cross(Tv, CamFwd); float L = dot(Rv, Rv); if (L > 1.175494351e-38) Rv *= rsqrt(L); } // along its path\n"
			"    else Rv = Data.Load(int3((Idx + 5u) % 4096u, (Idx + 5u) / 4096u, 0)).xyz; // fixed axes\n"
			"}\n"
			"float3 Vr = (Tv * S.z + Rv * S.w) * S.x;\n"
			"float3 Vt = (Tv * S.w - Rv * S.z) * S.y;\n"
			"float3 A = Vt - Vr, B = Vt + Vr;\n"
			"float3 O = Corner == 0u ? -B : Corner == 1u ? A : Corner == 2u ? -A : B;\n"
			"return P.xyz + O; // where the corner goes (world, cm)\n");
		const FString UVCode = FString(Slot) + TEXT(
			"float4 R = Data.Load(int3((Idx + 4u) % 4096u, (Idx + 4u) / 4096u, 0)); // lt, rb\n"
			"return Corner == 0u ? float2(R.x, R.w) : Corner == 1u ? float2(R.x, R.y) : Corner == 2u ? float2(R.z, R.w) : float2(R.z, R.y);\n");
		// The game's colours are in gamma space: into linear for Unreal.
		const FString RGCode = FString(Slot) + TEXT(
			"float4 C = Data.Load(int3((Idx + 1u) % 4096u, (Idx + 1u) / 4096u, 0));\n"
			"return pow(saturate(C.xy), 2.2);\n");
		const FString BACode = FString(Slot) + TEXT(
			"float4 C = Data.Load(int3((Idx + 1u) % 4096u, (Idx + 1u) / 4096u, 0));\n"
			"return float2(pow(saturate(C.z), 2.2), saturate(C.w));\n");
		auto* Sprite = AddCustom(Material, TEXT("XraySprite"), CMOT_Float3, *SpriteCode,
			{{TEXT("Data"), Data, 0}, {TEXT("SlotBase"), SlotBase, 0}, {TEXT("UV0"), MeshUV0, 0}, {TEXT("UV1"), MeshUV1, 0},
				{TEXT("CamRight"), CamRight, 0}, {TEXT("CamUp"), CamUp, 0}, {TEXT("CamFwd"), CamFwd, 0}},
			-1400, -200);
		// the offset from where the vertex is (the large world position stays out of the custom code)
		auto* Offset = Add<UMaterialExpressionSubtract>(Material, -1100, -300);
		Offset->A.Connect(0, Sprite);
		Offset->B.Connect(0, WorldPos);
		auto* SpriteUV = AddCustom(Material, TEXT("XraySpriteUV"), CMOT_Float2, *UVCode,
			{{TEXT("Data"), Data, 0}, {TEXT("SlotBase"), SlotBase, 0}, {TEXT("UV0"), MeshUV0, 0}, {TEXT("UV1"), MeshUV1, 0}}, -1400, 50);
		auto* SpriteRG = AddCustom(Material, TEXT("XraySpriteColourRG"), CMOT_Float2, *RGCode,
			{{TEXT("Data"), Data, 0}, {TEXT("SlotBase"), SlotBase, 0}, {TEXT("UV0"), MeshUV0, 0}, {TEXT("UV1"), MeshUV1, 0}}, -1400, 200);
		auto* SpriteBA = AddCustom(Material, TEXT("XraySpriteColourBA"), CMOT_Float2, *BACode,
			{{TEXT("Data"), Data, 0}, {TEXT("SlotBase"), SlotBase, 0}, {TEXT("UV0"), MeshUV0, 0}, {TEXT("UV1"), MeshUV1, 0}}, -1400, 350);

		// Pixels: the texture at the sprite's UVs times its colour.
		auto* TexUV = Add<UMaterialExpressionTextureCoordinate>(Material, -1000, -200);
		TexUV->CoordinateIndex = 0;
		auto* ColourRG = Add<UMaterialExpressionTextureCoordinate>(Material, -1000, 0);
		ColourRG->CoordinateIndex = 1;
		auto* ColourBA = Add<UMaterialExpressionTextureCoordinate>(Material, -1000, 100);
		ColourBA->CoordinateIndex = 2;
		auto* Base = AddTexture(Material, TEXT("Base"), DefaultColor, SAMPLERTYPE_Color, -800, -250);
		Base->Coordinates.Connect(0, TexUV);
		UMaterialEditorOnlyData* EditorData = Material->GetEditorOnlyData();
		if (bAdditive)
		{
			auto* UseAlpha = AddScalar(Material, TEXT("UseAlpha"), 0.0f, -800, 250);
			auto* Colour = AddCustom(Material, TEXT("GpuParticleAdd"), CMOT_Float3,
				TEXT("return T.rgb * float3(RG.x, RG.y, BA.x) * lerp(1.0, T.a * BA.y, UseAlpha);"),
				{{TEXT("T"), Base, 5}, {TEXT("RG"), ColourRG, 0}, {TEXT("BA"), ColourBA, 0}, {TEXT("UseAlpha"), UseAlpha, 0}}, -450, 0);
			EditorData->EmissiveColor.Connect(0, Colour);
		}
		else
		{
			auto* Colour = AddCustom(Material, TEXT("GpuParticleColour"), CMOT_Float3, TEXT("return T.rgb * float3(RG.x, RG.y, BA.x);"),
				{{TEXT("T"), Base, 5}, {TEXT("RG"), ColourRG, 0}, {TEXT("BA"), ColourBA, 0}}, -450, -50);
			auto* Alpha = AddCustom(Material, TEXT("GpuParticleAlpha"), CMOT_Float1, TEXT("return saturate(T.a * BA.y);"),
				{{TEXT("T"), Base, 5}, {TEXT("BA"), ColourBA, 0}}, -450, 100);
			EditorData->EmissiveColor.Connect(0, Colour);
			EditorData->Opacity.Connect(0, Alpha);
		}
		EditorData->WorldPositionOffset.Connect(0, Offset);
		EditorData->CustomizedUVs[0].Connect(0, SpriteUV);
		EditorData->CustomizedUVs[1].Connect(0, SpriteRG);
		EditorData->CustomizedUVs[2].Connect(0, SpriteBA);
		FinishMaterial(Material, bCreated);
	}

	/**
	 * M_NoolithTorchLight: the light function of the player's torch. X-Ray R2 projects the torch's
	 * spot_texture across the cone (tan(cone / 2) at the texture's edge) and multiplies the light by
	 * its colour as stored (no sRGB decoding). The light function's space has X along the beam.
	 * Parameters: Spot (texture), TanHalfAngle.
	 */
	static void CreateTorchLightFunction(UTexture2D* DefaultColor)
	{
		bool bCreated = false;
		UMaterial* Material = BeginMaterial(TEXT("M_NoolithTorchLight"), bCreated);
		Material->MaterialDomain = MD_LightFunction;
		auto* Light = Add<UMaterialExpressionLightVector>(Material, -900, 0);
		auto* TanHalf = AddScalar(Material, TEXT("TanHalfAngle"), 0.767f, -900, 100);
		auto* UV = AddCustom(Material, TEXT("TorchProjection"), CMOT_Float2,
			TEXT("float x = max(L.x, 1e-4);\n"
				 "return 0.5 + 0.5 * float2(L.y, -L.z) / (x * max(T, 1e-3));"),
			{{TEXT("L"), Light, 0}, {TEXT("T"), TanHalf, 0}}, -650, 0);
		auto* Spot = AddTexture(Material, TEXT("Spot"), DefaultColor, SAMPLERTYPE_Color, -400, 0);
		Spot->Coordinates.Connect(0, UV);
		auto* Colour = AddCustom(Material, TEXT("TorchColour"), CMOT_Float3,
			TEXT("if (any(UV < 0.0) || any(UV > 1.0)) return 0;\n"
				 "return pow(saturate(C), 1.0 / 2.2); // the texture's stored values, as X-Ray uses them"),
			{{TEXT("C"), Spot, OutRGB}, {TEXT("UV"), UV, 0}}, -150, 0);
		Material->GetEditorOnlyData()->EmissiveColor.Connect(0, Colour);
		FinishMaterial(Material, bCreated);
	}

	static void CreateAll()
	{
		UTexture2D* DefaultColor = CreateDefaultTexture(TEXT("T_NoolithDefaultColor"), FColor(128, 128, 128, 255), true);
		UTexture2D* DefaultMask = CreateDefaultTexture(TEXT("T_NoolithDefaultMask"), FColor(128, 128, 128, 128), false);
		CreateBaseMaterial(TEXT("M_NoolithOpaque"), BLEND_Opaque, DefaultColor, DefaultMask);
		CreateBaseMaterial(TEXT("M_NoolithMasked"), BLEND_Masked, DefaultColor, DefaultMask);
		CreateBaseMaterial(TEXT("M_NoolithFoliage"), BLEND_Masked, DefaultColor, DefaultMask, true);
		CreateBaseMaterial(TEXT("M_NoolithTranslucent"), BLEND_Translucent, DefaultColor, DefaultMask);
		CreateSkyMaterial(CreateDefaultCube(TEXT("T_NoolithDefaultSky"), FColor(128, 128, 128, 255)), DefaultColor);
		CreateTerrainMaterial(DefaultColor, DefaultMask);
		CreateGrassMaterial(DefaultColor);
		CreateWaterMaterial(DefaultColor);
		CreateHiddenMaterial();
		CreateGlassMaterial(DefaultColor);
		CreateParticleMaterial(DefaultColor, false);
		CreateParticleMaterial(DefaultColor, true);
		CreateGpuParticleMaterial(DefaultColor, DefaultMask, false);
		CreateGpuParticleMaterial(DefaultColor, DefaultMask, true);
		CreateTorchLightFunction(DefaultColor);
		FFileHelper::SaveStringToFile(FString::FromInt(NoolithBaseMaterials::Version), *NoolithBaseMaterials::VersionFile());
		UE_LOG(LogNoolith, Display, TEXT("Noolith base materials created in /Game/Noolith. Commit Content/Noolith."));
	}
}

static FAutoConsoleCommand GNoolithCreateBaseMaterials(
	TEXT("noolith.CreateBaseMaterials"),
	TEXT("Editor only: create (or overwrite) Noolith's base materials in /Game/Noolith/Materials."),
	FConsoleCommandDelegate::CreateStatic(&NoolithMaterialBuilder::CreateAll));

#endif // WITH_EDITOR

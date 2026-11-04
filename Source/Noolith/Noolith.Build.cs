using UnrealBuildTool;

public class Noolith : ModuleRules
{
	public Noolith(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;

		PublicDependencyModuleNames.AddRange(new string[]
		{
			"Core",
			"CoreUObject",
			"Engine",
			"InputCore",
			"EnhancedInput",
			"RenderCore",
			"RHI"
		});

		PrivateDependencyModuleNames.AddRange(new string[]
		{
			"Json",                    // converted data manifests
			"MeshDescription",         // building static meshes at runtime
			"StaticMeshDescription",
			"ProceduralMeshComponent"  // level collision cooked at runtime
		});

		// Editor-only tools (noolith.CreateBaseMaterials)
		if (Target.bBuildEditor)
		{
			PrivateDependencyModuleNames.AddRange(new string[]
			{
				"UnrealEd",
				"MaterialEditor",
				"AssetRegistry"
			});
		}

		// Added later as the remake grows:
		//   "UMG", "Slate", "SlateCore" - rebuilt UI
	}
}

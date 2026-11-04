using UnrealBuildTool;

public class Noolith : ModuleRules
{
	public Noolith(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;

		// The converter library reports errors with C++ exceptions.
		bEnableExceptions = true;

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
			"NoolithData",             // the converter library (converts game installs in-engine)
			"Json",                    // converted data manifests
			"MeshDescription",         // building static meshes at runtime
			"StaticMeshDescription",
			"ProceduralMeshComponent", // level collision cooked at runtime
			"Slate",                   // editor progress indicator for long tasks
			"SlateCore"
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

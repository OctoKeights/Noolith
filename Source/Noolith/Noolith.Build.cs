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
			"NoolithFfi",              // the game core in Rust, through its C interface (noolith.h)
			"NoolithGpu",              // the graphics card's work: grass, particles, the converter's texture pass
			"NoolithScript",           // the game's Lua scripts (LuaJIT, X-Ray's script engine)
			"Json",                    // converted data manifests
			"MeshDescription",         // building static meshes at runtime
			"StaticMeshDescription",
			"ProceduralMeshComponent", // level collision cooked at runtime
			"PhysicsCore",             // physics assets built at runtime (loose objects, doors, lamps)
			"Slate",                   // editor progress indicator for long tasks
			"SlateCore"
		});

		// Editor-only tools (noolith.CreateBaseMaterials, noolith.ImportNanite, noolith.Test, ...)
		if (Target.bBuildEditor)
		{
			PrivateDependencyModuleNames.AddRange(new string[]
			{
				"UnrealEd",
				"MaterialEditor",
				"AssetRegistry",
				"LevelEditor",  // noolith.Test starts Play in the level viewport
				"EngineSettings", // noolith.CreateMenuLevel sets the startup/default map
				"DeveloperToolSettings" // noolith.SetupPackaging (Project Settings > Packaging)
			});
		}

		// Added later as the remake grows:
		//   "UMG" - rebuilt UI
	}
}

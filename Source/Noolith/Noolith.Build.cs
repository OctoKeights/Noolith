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

		// Added later as the remake grows:
		//   "ProceduralMeshComponent" / "GeometryFramework" - building meshes from converted X-Ray data at runtime
		//   "UMG", "Slate", "SlateCore"                     - rebuilt UI
		//   "Json", "JsonUtilities"                         - configs converted from .ltx
		PrivateDependencyModuleNames.AddRange(new string[] { });
	}
}

using UnrealBuildTool;
using System.Collections.Generic;

public class NoolithTarget : TargetRules
{
	public NoolithTarget(TargetInfo Target) : base(Target)
	{
		Type = TargetType.Game;
		DefaultBuildSettings = BuildSettingsVersion.Latest;
		IncludeOrderVersion = EngineIncludeOrderVersion.Latest;
		ExtraModuleNames.Add("Noolith");
	}
}

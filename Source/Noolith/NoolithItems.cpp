#include "NoolithItems.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithCharacter.h"
#include "NoolithPopulation.h"
#include "NoolithScriptEngine.h"
#include "NoolithScripting.h"
#include "NoolithSound.h"

#include "NoolithData/Game/World.h"
#include "NoolithData/Ini.h"

#include "Components/SkeletalMeshComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/World.h"
#include "HAL/FileManager.h"
#include "Misc/Paths.h"

namespace
{
	FVector ItemFromXray(const float P[3])
	{
		return FVector(P[2], P[0], P[1]) * 100.0f;
	}

	void ItemToXray(const FVector& V, float Out[3])
	{
		Out[0] = static_cast<float>(V.Y) * 0.01f;
		Out[1] = static_cast<float>(V.Z) * 0.01f;
		Out[2] = static_cast<float>(V.X) * 0.01f;
	}

	FNoolithScriptEngine* ItemEngineOf(const UWorld* World)
	{
		const UNoolithScriptSubsystem* Scripts = UNoolithScriptSubsystem::Get(World);
		return Scripts ? Scripts->GetEngine() : nullptr;
	}

	/** The item's body: what moves with physics (a skeleton's bodies leave the actor where it was put). */
	UPrimitiveComponent* BodyOf(const ANoolithItem* Item)
	{
		if (!Item)
		{
			return nullptr;
		}
		if (USkeletalMeshComponent* Skeletal = Item->GetSkeletalMesh())
		{
			return Skeletal;
		}
		return Item->GetStaticMesh();
	}

	/** Where the item is now (the middle of its model: X-Ray's Center()). */
	FVector CentreOf(const ANoolithItem* Item)
	{
		const UPrimitiveComponent* Body = BodyOf(Item);
		return Body ? FVector(Body->Bounds.Origin) : (Item ? Item->GetActorLocation() : FVector::ZeroVector);
	}
}

UNoolithItemSubsystem* UNoolithItemSubsystem::Get(const UWorld* World)
{
	return World ? World->GetSubsystem<UNoolithItemSubsystem>() : nullptr;
}

TStatId UNoolithItemSubsystem::GetStatId() const
{
	RETURN_QUICK_DECLARE_CYCLE_STAT(UNoolithItemSubsystem, STATGROUP_Tickables);
}

bool UNoolithItemSubsystem::DoesSupportWorldType(const EWorldType::Type WorldType) const
{
	return WorldType == EWorldType::Game || WorldType == EWorldType::PIE;
}

void UNoolithItemSubsystem::Deinitialize()
{
	ClearLevel();
	Super::Deinitialize();
}

FString UNoolithItemSubsystem::ModelOf(const FString& Section) const
{
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(GetWorld());
	if (!Assets)
	{
		return FString();
	}
	const TSharedPtr<const FNoolithGameConfig> Config = FNoolithGameConfig::Get(Assets->GetGameDataDir());
	FString Visual;
	if (!Config || !Config->Value(Section, TEXT("visual"), Visual))
	{
		return FString();
	}
	Visual = Visual.TrimStartAndEnd().TrimQuotes().ToLower().Replace(TEXT("\\"), TEXT("/"));
	if (Visual.EndsWith(TEXT(".ogf")))
	{
		Visual.LeftChopInline(4);
	}
	return Visual.StartsWith(TEXT("meshes/")) ? Visual : TEXT("meshes/") + Visual;
}

ANoolithItem* UNoolithItemSubsystem::Spawn(uint32 Id, const FString& Section, const FString& Model, const FTransform& Where, bool bAwake)
{
	UWorld* World = GetWorld();
	if (!World || Model.IsEmpty())
	{
		return nullptr;
	}
	FActorSpawnParameters Params;
	Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
	ANoolithItem* Item = World->SpawnActor<ANoolithItem>(ANoolithItem::StaticClass(), Where, Params);
	if (!Item)
	{
		return nullptr;
	}
	// CPhysicItem: a skeleton's model with its bones' physics, else a box around it; ph_mass from the section.
	FNoolithShellSettings Settings;
	Settings.Type = 3;
	if (const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World))
	{
		if (const TSharedPtr<const FNoolithGameConfig> Config = FNoolithGameConfig::Get(Assets->GetGameDataDir()))
		{
			FString Mass;
			if (Config->Value(Section, TEXT("ph_mass"), Mass))
			{
				Settings.Mass = FCString::Atof(*Mass);
			}
		}
	}
	if (!Item->Setup(Model, Settings, bAwake))
	{
		UE_LOG(LogNoolith, Verbose, TEXT("Noolith: item %s (%s) could not be built"), *Section, *Model);
		Item->Destroy();
		return nullptr;
	}
	Item->ItemId = Id;
	Item->Section = Section;
#if WITH_EDITOR
	Item->SetActorLabel(FString::Printf(TEXT("item_%s_%u"), *Section, Id));
#endif
	Actors.Add(Id, Item);
	return Item;
}

void UNoolithItemSubsystem::AddLevelItems(const FString& Level, TArray<FNoolithLevelItem> Items)
{
	// The game's world needs the script engine (it keeps the player); it may come a moment later.
	PendingLevel = Level;
	PendingItems = MoveTemp(Items);
	bPending = true;
	RegisterPending(ItemEngineOf(GetWorld()));
}

void UNoolithItemSubsystem::RegisterPending(FNoolithScriptEngine* Engine)
{
	if (!bPending || !Engine)
	{
		return;
	}
	bPending = false;
	ClearLevel();
	Engine->SetWorldLevel(PendingLevel);
	noolith::game::World& World = Engine->GetGameWorld();
	// What was dropped here before.
	for (const noolith::game::WorldItem& W : World.Items())
	{
		Spawn(W.id, UTF8_TO_TCHAR(W.section.c_str()), ModelOf(UTF8_TO_TCHAR(W.section.c_str())), FTransform(ItemFromXray(W.position)), false);
	}
	// The level's own, unless taken.
	int32 Placed = 0;
	for (const FNoolithLevelItem& Item : PendingItems)
	{
		noolith::game::WorldItem W;
		W.section = TCHAR_TO_UTF8(*Item.Section);
		W.spawnKey = TCHAR_TO_UTF8(*Item.SpawnKey);
		ItemToXray(Item.Where.GetLocation(), W.position);
		const uint32 Id = World.AddSpawned(W);
		if (Id != 0 && !Actors.Contains(Id) && Spawn(Id, Item.Section, Item.Model, Item.Where, false))
		{
			++Placed;
		}
	}
	UE_LOG(LogNoolith, Log, TEXT("Noolith: %d items lying on %s"), Placed, *PendingLevel);
	PendingItems.Reset();
}

void UNoolithItemSubsystem::SpawnWorldItem(uint32 Id)
{
	FNoolithScriptEngine* Engine = ItemEngineOf(GetWorld());
	const noolith::game::WorldItem* W = Engine ? Engine->GetGameWorld().Find(Id) : nullptr;
	if (!W || Actors.Contains(Id))
	{
		return;
	}
	const FString Section = UTF8_TO_TCHAR(W->section.c_str());
	// Thrown: it falls from where it was let go.
	Spawn(Id, Section, ModelOf(Section), FTransform(ItemFromXray(W->position)), true);
}

ANoolithItem* UNoolithItemSubsystem::ThrowOut(const FString& Section, const FVector& Where, const FVector& Impulse)
{
	FNoolithScriptEngine* Engine = ItemEngineOf(GetWorld());
	if (!Engine)
	{
		return nullptr;
	}
	float P[3];
	ItemToXray(Where, P);
	const uint32 Id = Engine->GetGameWorld().AddNew(TCHAR_TO_UTF8(*Section), P);
	ANoolithItem* Item = Spawn(Id, Section, ModelOf(Section), FTransform(Where), true);
	if (!Item)
	{
		Engine->GetGameWorld().Take(Id); // nothing to show: not left lying unseen
		return nullptr;
	}
	if (UPrimitiveComponent* Body = BodyOf(Item); Body && Body->IsSimulatingPhysics() && !Impulse.IsNearlyZero())
	{
		// X-Ray's impulse on the item's shell, as a change of speed (cm/s).
		const float Mass = FMath::Max(0.1f, Body->CalculateMass());
		Body->AddImpulse(Impulse.GetClampedToMaxSize(30.0f * Mass) / Mass * 100.0f, NAME_None, true);
	}
	return Item;
}

void UNoolithItemSubsystem::ClearLevel()
{
	for (const TPair<uint32, TWeakObjectPtr<ANoolithItem>>& Pair : Actors)
	{
		if (ANoolithItem* Item = Pair.Value.Get())
		{
			Item->Destroy();
		}
	}
	Actors.Reset();
}

void UNoolithItemSubsystem::Tick(float DeltaTime)
{
	FNoolithScriptEngine* Engine = ItemEngineOf(GetWorld());
	RegisterPending(Engine);
	// Every half second the items' places go into the game's world (they fall, roll, are pushed).
	SyncTimer -= DeltaTime;
	if (!Engine || SyncTimer > 0.0f)
	{
		return;
	}
	SyncTimer = 0.5f;
	noolith::game::World& World = Engine->GetGameWorld();
	for (auto It = Actors.CreateIterator(); It; ++It)
	{
		const ANoolithItem* Item = It.Value().Get();
		if (!Item)
		{
			It.RemoveCurrent();
			continue;
		}
		float P[3];
		ItemToXray(CentreOf(Item), P);
		World.Move(It.Key(), P);
	}
}

void UNoolithItemSubsystem::UpdatePickup(FNoolithScriptEngine* Engine, ANoolithCharacter* Player, const FVector& Eye, const FVector& Direction)
{
	UWorld* World = GetWorld();
	if (!Engine || !Player || !World)
	{
		return;
	}
	// The items' places now (the ones near the player), for the choice.
	noolith::game::World& GameWorld = Engine->GetGameWorld();
	for (const TPair<uint32, TWeakObjectPtr<ANoolithItem>>& Pair : Actors)
	{
		if (const ANoolithItem* Item = Pair.Value.Get(); Item && FVector::DistSquared(CentreOf(Item), Eye) < 400.0 * 400.0)
		{
			float P[3];
			ItemToXray(CentreOf(Item), P);
			GameWorld.Move(Pair.Key, P);
		}
	}
	FVector Feet = Player->GetActorLocation();
	Feet.Z -= Player->GetSimpleCollisionHalfHeight();
	// CanPickItem: nothing between the eye and the item.
	auto Visible = [&](uint32 Id) {
		const TWeakObjectPtr<ANoolithItem>* Found = Actors.Find(Id);
		const ANoolithItem* Item = Found ? Found->Get() : nullptr;
		if (!Item)
		{
			return false;
		}
		FHitResult Hit;
		FCollisionQueryParams Params(SCENE_QUERY_STAT(NoolithPickup), true, Player);
		return !World->LineTraceSingleByChannel(Hit, Eye, CentreOf(Item), ECC_Visibility, Params) || Hit.GetActor() == Item;
	};
	const uint32 Candidate = Engine->UpdatePickup(Feet, Eye, Direction, Visible);
	if (Engine->TakeUseRequest() && Candidate != 0 && Engine->PickUp(Candidate))
	{
		if (TWeakObjectPtr<ANoolithItem>* Found = Actors.Find(Candidate))
		{
			if (ANoolithItem* Item = Found->Get())
			{
				Item->Destroy();
			}
		}
		Actors.Remove(Candidate);
		// The inventory's sound for something taken.
		if (UNoolithSoundSubsystem* Sounds = UNoolithSoundSubsystem::Get(World))
		{
			Sounds->Play(TEXT("interface\\inv_ruck"), nullptr, 1.0f, 1.0f, false, false, true);
		}
	}
}

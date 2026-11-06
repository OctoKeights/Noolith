#include "NoolithPopulation.h"
#include "Noolith.h"

#include "NoolithData/LevelSpawn.h"

#include "HAL/FileManager.h"
#include "Misc/Crc.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Misc/ScopeLock.h"

namespace NoolithPopulationDetail
{
	FCriticalSection CacheLock;
	TMap<FString, TSharedPtr<const FNoolithGameConfig>> Configs;
	TMap<FString, TSharedPtr<const FNoolithAllSpawn>> Spawns;

	/** X-Ray metres (x right, y up, z forward) -> Unreal cm. */
	FVector XrayToUnreal(const float P[3])
	{
		return FVector(P[2], P[0], P[1]) * 100.0;
	}

	/**
	 * The value a condition list gives at the start of a game: "{+info} a, {-info} b, c" -> the
	 * first entry whose condition holds with no info portions given yet (a {+...} doesn't, a {-...}
	 * does). %effects% are ignored.
	 */
	FString Default(const FString& Value)
	{
		TArray<FString> Entries;
		Value.ParseIntoArray(Entries, TEXT(","), true);
		for (FString Entry : Entries)
		{
			int32 Effect;
			while ((Effect = Entry.Find(TEXT("%"))) != INDEX_NONE)
			{
				const int32 End = Entry.Find(TEXT("%"), ESearchCase::CaseSensitive, ESearchDir::FromStart, Effect + 1);
				Entry = Entry.Left(Effect) + (End != INDEX_NONE ? Entry.Mid(End + 1) : FString());
			}
			Entry.TrimStartAndEndInline();
			if (Entry.StartsWith(TEXT("{")))
			{
				const int32 Close = Entry.Find(TEXT("}"));
				const FString Condition = Close != INDEX_NONE ? Entry.Mid(1, Close - 1) : FString();
				if (Condition.Contains(TEXT("+")) || Condition.Contains(TEXT("=")) || Condition.Contains(TEXT("!")))
				{
					continue; // needs something to have happened
				}
				Entry = Close != INDEX_NONE ? Entry.Mid(Close + 1).TrimStartAndEnd() : FString();
			}
			if (!Entry.IsEmpty())
			{
				return Entry;
			}
		}
		return FString();
	}

	TArray<FString> List(const FString& Value)
	{
		TArray<FString> Out, Parts;
		Value.ParseIntoArray(Parts, TEXT(","), true);
		for (FString& Part : Parts)
		{
			Part.TrimStartAndEndInline();
			if (!Part.IsEmpty() && !Part.StartsWith(TEXT("{")))
			{
				Out.Add(Part.ToLower());
			}
		}
		return Out;
	}

	/** The text between <Tag> and </Tag> inside Block, trimmed. */
	FString Element(const FString& Block, const TCHAR* Tag)
	{
		const FString Open = FString::Printf(TEXT("<%s>"), Tag), Close = FString::Printf(TEXT("</%s>"), Tag);
		const int32 A = Block.Find(Open);
		const int32 B = A != INDEX_NONE ? Block.Find(Close, ESearchCase::IgnoreCase, ESearchDir::FromStart, A) : INDEX_NONE;
		return B != INDEX_NONE ? Block.Mid(A + Open.Len(), B - A - Open.Len()).TrimStartAndEnd() : FString();
	}

	FString Attribute(const FString& Tag, const TCHAR* Name)
	{
		const int32 At = Tag.Find(FString(Name) + TEXT("="));
		if (At == INDEX_NONE)
		{
			return FString();
		}
		int32 Q = At + FCString::Strlen(Name) + 1;
		while (Q < Tag.Len() && Tag[Q] != TEXT('"') && Tag[Q] != TEXT('\''))
		{
			++Q;
		}
		const TCHAR Quote = Q < Tag.Len() ? Tag[Q] : TEXT('"');
		int32 End = Q + 1;
		while (End < Tag.Len() && Tag[End] != Quote)
		{
			++End;
		}
		return Q < Tag.Len() ? Tag.Mid(Q + 1, End - Q - 1).TrimStartAndEnd() : FString();
	}

	/** Each <Tag ...> ... </Tag> block of a file: its opening tag and its content. */
	template <typename Fn>
	void ForEachBlock(const FString& Text, const TCHAR* Tag, Fn&& Callback)
	{
		const FString Open = FString(TEXT("<")) + Tag, Close = FString::Printf(TEXT("</%s>"), Tag);
		int32 From = 0;
		while (true)
		{
			const int32 A = Text.Find(Open, ESearchCase::IgnoreCase, ESearchDir::FromStart, From);
			if (A == INDEX_NONE)
			{
				break;
			}
			const TCHAR After = A + Open.Len() < Text.Len() ? Text[A + Open.Len()] : TEXT('>');
			if (After != TEXT(' ') && After != TEXT('\t') && After != TEXT('>') && After != TEXT('\r') && After != TEXT('\n'))
			{
				From = A + Open.Len(); // a longer tag name (<character_...>)
				continue;
			}
			const int32 TagEnd = Text.Find(TEXT(">"), ESearchCase::CaseSensitive, ESearchDir::FromStart, A);
			const int32 B = TagEnd != INDEX_NONE ? Text.Find(Close, ESearchCase::IgnoreCase, ESearchDir::FromStart, TagEnd) : INDEX_NONE;
			if (B == INDEX_NONE)
			{
				break;
			}
			Callback(Text.Mid(A, TagEnd - A + 1), Text.Mid(TagEnd + 1, B - TagEnd - 1));
			From = B + Close.Len();
		}
	}

	// ---- X-Ray chunks and packets ----

	struct FSpawnReader
	{
		const uint8* Data = nullptr;
		int64 Size = 0, Pos = 0;
		bool bOk = true;

		bool Has(int64 N) const { return bOk && Pos + N <= Size; }
		template <typename T>
		T Get()
		{
			T V{};
			if (!Has(sizeof(T)))
			{
				bOk = false;
				return V;
			}
			FMemory::Memcpy(&V, Data + Pos, sizeof(T));
			Pos += sizeof(T);
			return V;
		}
		FString StringZ()
		{
			int64 End = Pos;
			while (End < Size && Data[End] != 0)
			{
				++End;
			}
			if (End >= Size)
			{
				bOk = false;
				return FString();
			}
			FString Out;
			for (int64 I = Pos; I < End; ++I)
			{
				Out.AppendChar(static_cast<TCHAR>(Data[I] < 0x80 ? Data[I] : '?'));
			}
			Pos = End + 1;
			return Out;
		}
		void Vec3(float Out[3])
		{
			for (int32 I = 0; I < 3; ++I)
			{
				Out[I] = Get<float>();
			}
		}
	};

	/** Sub-chunks of [Begin, End): (id, offset, size). */
	template <typename Fn>
	void ForEachChunk(const TArray64<uint8>& Bytes, int64 Begin, int64 End, Fn&& Callback)
	{
		int64 P = Begin;
		while (P + 8 <= End)
		{
			uint32 Id, Size;
			FMemory::Memcpy(&Id, Bytes.GetData() + P, 4);
			FMemory::Memcpy(&Size, Bytes.GetData() + P + 4, 4);
			P += 8;
			if (P + Size > End)
			{
				break;
			}
			if ((Id & 0x80000000u) == 0) // (compressed chunks aren't used in these files)
			{
				Callback(Id, P, static_cast<int64>(Size));
			}
			P += Size;
		}
	}

	bool FindChunk(const TArray64<uint8>& Bytes, int64 Begin, int64 End, uint32 Wanted, int64& OutPos, int64& OutSize)
	{
		bool bFound = false;
		ForEachChunk(Bytes, Begin, End, [&](uint32 Id, int64 P, int64 S)
		{
			if (!bFound && Id == Wanted)
			{
				OutPos = P;
				OutSize = S;
				bFound = true;
			}
		});
		return bFound;
	}

	/** Printable zero-terminated strings (3+ characters) of a byte range. */
	TArray<FString> Strings(const uint8* P, int64 N)
	{
		TArray<FString> Out;
		int64 Start = 0;
		for (int64 I = 0; I < N; ++I)
		{
			const uint8 C = P[I];
			if (C == 0)
			{
				if (I - Start >= 3)
				{
					FString S;
					for (int64 K = Start; K < I; ++K)
					{
						S.AppendChar(static_cast<TCHAR>(P[K]));
					}
					Out.Add(S);
				}
				Start = I + 1;
			}
			else if (C < 0x20 || C > 0x7E)
			{
				Start = I + 1;
			}
		}
		return Out;
	}

	/** CSE_Abstract::Spawn_Read, up to the entity's state (whose first u16 is its graph vertex). */
	bool ReadSpawnPacket(const uint8* Data, int64 Size, FNoolithAllSpawn::FObject& Out)
	{
		FSpawnReader R{Data, Size};
		if (R.Get<uint16>() != 1) // M_SPAWN
		{
			return false;
		}
		Out.Section = R.StringZ().ToLower();
		Out.Name = R.StringZ().ToLower();
		R.Get<uint8>(); // game id
		R.Get<uint8>(); // RP
		float Position[3], Angles[3];
		R.Vec3(Position);
		R.Vec3(Angles);
		R.Get<uint16>(); // respawn time
		R.Get<uint16>(); // id
		Out.Parent = R.Get<uint16>();
		R.Get<uint16>(); // phantom
		const uint16 Flags = R.Get<uint16>();
		const uint16 Version = (Flags & (1 << 5)) ? R.Get<uint16>() : 0;
		if (!R.bOk || Version == 0)
		{
			return false;
		}
		if (Version > 120)
		{
			R.Get<uint16>(); // game type
		}
		if (Version > 69)
		{
			R.Get<uint16>(); // script version
		}
		if (Version > 70)
		{
			const int64 ClientData = Version > 93 ? R.Get<uint16>() : R.Get<uint8>();
			R.Pos += ClientData;
		}
		if (Version > 79)
		{
			R.Get<uint16>(); // spawn id
		}
		if (Version < 112)
		{
			if (Version > 82)
			{
				R.Get<float>(); // spawn probability
			}
			if (Version > 83)
			{
				R.Get<uint32>(); // spawn flags
				R.StringZ();     // spawn control
				R.Get<uint32>(); // max spawn count
				R.Get<uint64>(); // min spawn interval
				R.Get<uint64>(); // max spawn interval
			}
		}
		const uint16 StateSize = R.Get<uint16>();
		if (!R.bOk || StateSize < 2 || !R.Has(StateSize - 2))
		{
			return false;
		}
		Out.GraphVertex = R.Get<uint16>(); // CSE_ALifeObject::STATE_Read: m_tGraphID first
		Out.Strings = Strings(Data + R.Pos, FMath::Min<int64>(StateSize, Size - R.Pos));
		Out.Position = XrayToUnreal(Position);
		Out.Angles = FVector(Angles[0], Angles[1], Angles[2]);
		const std::array<float, 12> M = noolith::XrayAnglesToUnreal(Angles, Position);
		const FVector AxisX(M[0], M[1], M[2]), AxisY(M[3], M[4], M[5]), AxisZ(M[6], M[7], M[8]), Origin(M[9], M[10], M[11]);
		FMatrix Matrix = FMatrix::Identity;
		Matrix.SetAxes(&AxisX, &AxisY, &AxisZ, &Origin);
		Out.Transform = FTransform(Matrix);
		return true;
	}

	/** CGameGraph's header, levels and vertices (each vertex's level). */
	bool ReadGameGraph(const uint8* Data, int64 Size, FNoolithAllSpawn& Out)
	{
		FSpawnReader R{Data, Size};
		const uint8 Version = R.Get<uint8>();
		uint32 VertexCount = 0, LevelCount = 0;
		if (Version >= 9) // Clear Sky, Call of Pripyat
		{
			VertexCount = R.Get<uint16>();
			R.Get<uint32>(); // edges
			R.Get<uint32>(); // death points
			R.Pos += 16;     // guid
			LevelCount = R.Get<uint8>();
		}
		else // Shadow of Chernobyl: u32 version, u32 level count, vertices, edges, death points, guid
		{
			R.Pos = 0;
			R.Get<uint32>();
			LevelCount = R.Get<uint32>();
			VertexCount = R.Get<uint32>();
			R.Get<uint32>();
			R.Get<uint32>();
			R.Pos += 16;
		}
		for (uint32 L = 0; L < LevelCount && R.bOk; ++L)
		{
			const FString Name = R.StringZ().ToLower();
			float Offset[3];
			R.Vec3(Offset);
			const uint8 Id = R.Get<uint8>();
			R.StringZ(); // section
			R.Pos += 16; // guid
			Out.Levels.Add(Id, Name);
		}
		if (!R.bOk || !R.Has(static_cast<int64>(VertexCount) * 42))
		{
			return false;
		}
		Out.VertexLevel.SetNumUninitialized(VertexCount);
		for (uint32 V = 0; V < VertexCount; ++V)
		{
			uint32 Packed;
			FMemory::Memcpy(&Packed, Data + R.Pos + static_cast<int64>(V) * 42 + 24, 4);
			Out.VertexLevel[V] = static_cast<uint8>(Packed & 0xFF);
		}
		return true;
	}
}

// ---- Game configuration -------------------------------------------------------------------------

TSharedPtr<const FNoolithGameConfig> FNoolithGameConfig::Get(const FString& DataDir)
{
	using namespace NoolithPopulationDetail;
	FScopeLock Lock(&CacheLock);
	if (const TSharedPtr<const FNoolithGameConfig>* Found = Configs.Find(DataDir))
	{
		return *Found;
	}
	TSharedPtr<FNoolithGameConfig> Config = MakeShared<FNoolithGameConfig>();
	for (const TCHAR* Name : {TEXT("configs"), TEXT("config")})
	{
		if (IFileManager::Get().FileExists(*FPaths::Combine(DataDir, Name, TEXT("system.ltx"))))
		{
			Config->ConfigDir = FPaths::Combine(DataDir, Name);
			break;
		}
	}
	if (Config->ConfigDir.IsEmpty())
	{
		Config.Reset();
	}
	else
	{
		Config->LoadLtx(FPaths::Combine(Config->ConfigDir, TEXT("system.ltx")), 0);
		Config->LoadCharacters();
	}
	Configs.Add(DataDir, Config);
	return Config;
}

void FNoolithGameConfig::LoadLtx(const FString& File, int32 Depth)
{
	FString Text;
	if (Depth > 24 || !FFileHelper::LoadFileToString(Text, *File))
	{
		return;
	}
	TArray<FString> TextLines;
	Text.ParseIntoArrayLines(TextLines);
	FSection* Current = nullptr;
	for (FString Line : TextLines)
	{
		Line.TrimStartAndEndInline();
		if (Line.StartsWith(TEXT("#include")))
		{
			int32 Open, Close;
			if (Line.FindChar(TEXT('"'), Open) && Line.FindLastChar(TEXT('"'), Close) && Close > Open)
			{
				const FString Path = FPaths::Combine(FPaths::GetPath(File), Line.Mid(Open + 1, Close - Open - 1).Replace(TEXT("\\"), TEXT("/")));
				if (Path.Contains(TEXT("*")))
				{
					TArray<FString> Found;
					IFileManager::Get().FindFiles(Found, *Path, true, false);
					Found.Sort();
					for (const FString& Name : Found)
					{
						LoadLtx(FPaths::Combine(FPaths::GetPath(Path), Name), Depth + 1);
					}
				}
				else
				{
					LoadLtx(Path, Depth + 1);
				}
			}
			continue;
		}
		int32 Comment;
		if (Line.FindChar(TEXT(';'), Comment))
		{
			Line.LeftInline(Comment);
			Line.TrimEndInline();
		}
		if (Line.IsEmpty())
		{
			continue;
		}
		if (Line.StartsWith(TEXT("[")))
		{
			int32 Close;
			if (!Line.FindChar(TEXT(']'), Close))
			{
				continue;
			}
			const FString Name = Line.Mid(1, Close - 1).TrimStartAndEnd().ToLower();
			Current = &Sections.FindOrAdd(Name);
			const FString Rest = Line.Mid(Close + 1).TrimStartAndEnd();
			if (Rest.StartsWith(TEXT(":")))
			{
				TArray<FString> Parents;
				Rest.Mid(1).ParseIntoArray(Parents, TEXT(","), true);
				for (const FString& Parent : Parents)
				{
					Current->Parents.Add(Parent.TrimStartAndEnd().ToLower());
				}
			}
			continue;
		}
		if (!Current)
		{
			continue;
		}
		FString Key = Line, Value;
		if (Line.Split(TEXT("="), &Key, &Value))
		{
			Value.TrimStartAndEndInline();
			if (Value.Len() >= 2 && Value.StartsWith(TEXT("\"")) && Value.EndsWith(TEXT("\"")))
			{
				Value = Value.Mid(1, Value.Len() - 2);
			}
		}
		Key = Key.TrimStartAndEnd().ToLower();
		Current->Lines.Emplace(Key, Value);
		Current->Own.Add(Key, Value);
	}
}

void FNoolithGameConfig::LoadCharacters()
{
	using namespace NoolithPopulationDetail;
	const FString Gameplay = FPaths::Combine(ConfigDir, TEXT("gameplay"));
	auto Files = [&](const TCHAR* Key, const TCHAR* Fallback)
	{
		TArray<FString> Out;
		FString Names;
		if (Value(TEXT("profiles"), Key, Names))
		{
			for (const FString& Name : List(Names))
			{
				Out.Add(FPaths::Combine(Gameplay, Name + TEXT(".xml")));
			}
		}
		if (Out.Num() == 0)
		{
			TArray<FString> Found;
			IFileManager::Get().FindFiles(Found, *FPaths::Combine(Gameplay, Fallback), true, false);
			for (const FString& Name : Found)
			{
				Out.Add(FPaths::Combine(Gameplay, Name));
			}
		}
		return Out;
	};
	for (const FString& File : Files(TEXT("specific_characters_files"), TEXT("character_desc*.xml")))
	{
		FString Text;
		if (!FFileHelper::LoadFileToString(Text, *File))
		{
			continue;
		}
		ForEachBlock(Text, TEXT("specific_character"), [&](const FString& Tag, const FString& Body)
		{
			const FString Id = Attribute(Tag, TEXT("id")).ToLower();
			const FString Visual = Element(Body, TEXT("visual"));
			const FString Class = Element(Body, TEXT("class")).ToLower();
			if (Id.IsEmpty() || Visual.IsEmpty())
			{
				return;
			}
			SpecificVisual.Add(Id, Visual);
			SpecificByClass.FindOrAdd(Class.IsEmpty() ? Id : Class).Add(Id);
		});
	}
	for (const FString& File : Files(TEXT("files"), TEXT("npc_profile*.xml")))
	{
		FString Text;
		if (!FFileHelper::LoadFileToString(Text, *File))
		{
			continue;
		}
		ForEachBlock(Text, TEXT("character"), [&](const FString& Tag, const FString& Body)
		{
			const FString Id = Attribute(Tag, TEXT("id")).ToLower();
			const FString Class = Element(Body, TEXT("class")).ToLower();
			if (!Id.IsEmpty() && !Class.IsEmpty())
			{
				ProfileClass.Add(Id, Class);
			}
		});
	}
}

bool FNoolithGameConfig::HasSection(const FString& Section) const
{
	return Sections.Contains(Section.ToLower());
}

bool FNoolithGameConfig::Value(const FString& Section, const FString& Key, FString& Out) const
{
	// Own keys first, then the parents in order (CInifile: a section's parents are merged in first,
	// its own lines override them).
	TArray<FString> Stack{Section.ToLower()};
	TSet<FString> Seen;
	const FString K = Key.ToLower();
	while (Stack.Num() > 0)
	{
		const FString Name = Stack[0];
		Stack.RemoveAt(0);
		if (Seen.Contains(Name))
		{
			continue;
		}
		Seen.Add(Name);
		const FSection* S = Sections.Find(Name);
		if (!S)
		{
			continue;
		}
		if (const FString* V = S->Own.Find(K))
		{
			Out = *V;
			return true;
		}
		Stack.Append(S->Parents);
	}
	return false;
}

const TArray<TPair<FString, FString>>* FNoolithGameConfig::Lines(const FString& Section) const
{
	const FSection* S = Sections.Find(Section.ToLower());
	return S ? &S->Lines : nullptr;
}

FString FNoolithGameConfig::ProfileVisual(const FString& Profile, uint32 Pick) const
{
	// CSpecificCharacter: a profile names a character class (npc_profile.xml); one of the specific
	// characters of that class is chosen. A profile can also be a specific character itself.
	const FString Id = Profile.ToLower();
	if (const FString* Visual = SpecificVisual.Find(Id))
	{
		return *Visual;
	}
	const FString* Class = ProfileClass.Find(Id);
	const TArray<FString>* Candidates = SpecificByClass.Find(Class ? *Class : Id);
	if (!Candidates || Candidates->Num() == 0)
	{
		return FString();
	}
	const FString* Visual = SpecificVisual.Find((*Candidates)[Pick % Candidates->Num()]);
	return Visual ? *Visual : FString();
}

// ---- all.spawn ----------------------------------------------------------------------------------

TSharedPtr<const FNoolithAllSpawn> FNoolithAllSpawn::Get(const FString& DataDir)
{
	using namespace NoolithPopulationDetail;
	FScopeLock Lock(&CacheLock);
	if (const TSharedPtr<const FNoolithAllSpawn>* Found = Spawns.Find(DataDir))
	{
		return *Found;
	}
	TSharedPtr<FNoolithAllSpawn> Spawn = MakeShared<FNoolithAllSpawn>();
	if (!Spawn->Load(DataDir))
	{
		Spawn.Reset();
	}
	Spawns.Add(DataDir, Spawn);
	return Spawn;
}

bool FNoolithAllSpawn::Load(const FString& DataDir)
{
	using namespace NoolithPopulationDetail;
	TArray64<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *FPaths::Combine(DataDir, TEXT("spawns"), TEXT("all.spawn"))))
	{
		return false;
	}
	const int64 Size = Bytes.Num();

	// Chunk 1: the spawn graph; each vertex: chunk 1 = CServerEntityWrapper (chunk 0 = spawn packet).
	int64 SpawnPos, SpawnSize, VerticesPos, VerticesSize;
	if (FindChunk(Bytes, 0, Size, 1, SpawnPos, SpawnSize) && FindChunk(Bytes, SpawnPos, SpawnPos + SpawnSize, 1, VerticesPos, VerticesSize))
	{
		ForEachChunk(Bytes, VerticesPos, VerticesPos + VerticesSize, [&](uint32, int64 VPos, int64 VSize)
		{
			int64 DataPos, DataSize, PacketPos, PacketSize;
			if (FindChunk(Bytes, VPos, VPos + VSize, 1, DataPos, DataSize) &&
				FindChunk(Bytes, DataPos, DataPos + DataSize, 0, PacketPos, PacketSize) && PacketSize > 2)
			{
				FObject Object;
				if (ReadSpawnPacket(Bytes.GetData() + PacketPos + 2, PacketSize - 2, Object)) // (u16 packet size first)
				{
					Objects.Add(MoveTemp(Object));
				}
			}
		});
	}

	// Chunk 3: patrol paths; each: chunk 0 = name, chunk 1 = graph of points (chunk 1 = vertices,
	// each chunk 1 = CPatrolPoint: name, position, flags, level vertex, game vertex).
	int64 PatrolPos, PatrolSize, PathsPos, PathsSize;
	if (FindChunk(Bytes, 0, Size, 3, PatrolPos, PatrolSize) && FindChunk(Bytes, PatrolPos, PatrolPos + PatrolSize, 1, PathsPos, PathsSize))
	{
		ForEachChunk(Bytes, PathsPos, PathsPos + PathsSize, [&](uint32, int64 PathPos, int64 PathSize)
		{
			int64 NamePos, NameSize, GraphPos, GraphSize, PointsPos, PointsSize;
			if (!FindChunk(Bytes, PathPos, PathPos + PathSize, 0, NamePos, NameSize) ||
				!FindChunk(Bytes, PathPos, PathPos + PathSize, 1, GraphPos, GraphSize) ||
				!FindChunk(Bytes, GraphPos, GraphPos + GraphSize, 1, PointsPos, PointsSize))
			{
				return;
			}
			FSpawnReader NameReader{Bytes.GetData() + NamePos, NameSize};
			TArray<FPatrolPoint>& Points = Patrols.Add(NameReader.StringZ().ToLower());
			ForEachChunk(Bytes, PointsPos, PointsPos + PointsSize, [&](uint32, int64 PPos, int64 PSize)
			{
				int64 PointPos, PointSize;
				if (!FindChunk(Bytes, PPos, PPos + PSize, 1, PointPos, PointSize))
				{
					return;
				}
				FSpawnReader R{Bytes.GetData() + PointPos, PointSize};
				R.StringZ();
				float Position[3];
				R.Vec3(Position);
				R.Get<uint32>(); // flags
				R.Get<uint32>(); // level vertex
				FPatrolPoint& Point = Points.AddDefaulted_GetRef();
				Point.Position = XrayToUnreal(Position);
				Point.GraphVertex = R.Get<uint16>();
			});
		});
	}

	// The game graph: chunk 4 of all.spawn (Call of Pripyat), else game.graph beside it.
	int64 GraphPos, GraphSize;
	if (FindChunk(Bytes, 0, Size, 4, GraphPos, GraphSize))
	{
		ReadGameGraph(Bytes.GetData() + GraphPos, GraphSize, *this);
	}
	else
	{
		for (const FString& File : {FPaths::Combine(DataDir, TEXT("game.graph")), FPaths::Combine(DataDir, TEXT("ai"), TEXT("game.graph"))})
		{
			TArray64<uint8> Graph;
			if (FFileHelper::LoadFileToArray(Graph, *File) && ReadGameGraph(Graph.GetData(), Graph.Num(), *this))
			{
				break;
			}
		}
	}
	return Objects.Num() > 0;
}

FString FNoolithAllSpawn::LevelOf(uint16 GraphVertex) const
{
	if (!VertexLevel.IsValidIndex(GraphVertex))
	{
		return FString();
	}
	const FString* Name = Levels.Find(VertexLevel[GraphVertex]);
	return Name ? *Name : FString();
}

// ---- Population ---------------------------------------------------------------------------------

TArray<FNoolithPlacement> NoolithLevelPopulation(const FString& DataDir, const FString& InLevel)
{
	using namespace NoolithPopulationDetail;
	TArray<FNoolithPlacement> Out;
	const FString Level = InLevel.ToLower();
	const TSharedPtr<const FNoolithGameConfig> Config = FNoolithGameConfig::Get(DataDir);
	const TSharedPtr<const FNoolithAllSpawn> Spawn = FNoolithAllSpawn::Get(DataDir);
	if (!Spawn)
	{
		return Out;
	}

	// Shadow of Chernobyl, Clear Sky: creatures placed in all.spawn, with their model in their state.
	for (const FNoolithAllSpawn::FObject& Object : Spawn->Objects)
	{
		if (Object.Parent != 0xFFFF || Spawn->LevelOf(Object.GraphVertex) != Level)
		{
			continue;
		}
		for (const FString& String : Object.Strings)
		{
			const FString Lower = String.ToLower();
			if (Lower.StartsWith(TEXT("actors\\")) || Lower.StartsWith(TEXT("monsters\\")))
			{
				Out.Add({Object.Name, String, Object.Transform});
				break;
			}
		}
	}

	// Call of Pripyat: the simulation's start positions for the level.
	const TArray<TPair<FString, FString>>* Start = Config ? Config->Lines(TEXT("start_position_") + Level) : nullptr;
	if (!Start)
	{
		return Out;
	}
	auto SmartPosition = [&](const FString& Smart, FVector& OutPosition)
	{
		for (const FNoolithAllSpawn::FObject& Object : Spawn->Objects)
		{
			if (Object.Name == Smart)
			{
				OutPosition = Object.Position;
				return true;
			}
		}
		return false;
	};
	auto MemberModel = [&](const FString& Section, uint32 Pick)
	{
		FString Profile, Visual;
		if (Config->Value(Section, TEXT("character_profile"), Profile) && !Profile.TrimStartAndEnd().IsEmpty())
		{
			Visual = Config->ProfileVisual(Profile.TrimStartAndEnd(), Pick);
		}
		if (Visual.IsEmpty())
		{
			Config->Value(Section, TEXT("visual"), Visual);
		}
		return Visual.TrimStartAndEnd();
	};

	TMap<FString, int32> Repeats; // the same squad listed again starts again (another copy)
	for (const TPair<FString, FString>& Line : *Start)
	{
		const FString Squad = Line.Key;
		const FString Smart = Line.Value.TrimStartAndEnd().ToLower();
		const int32 Copy = Repeats.FindOrAdd(Squad)++;
		const uint32 Seed = FCrc::StrCrc32(*FString::Printf(TEXT("%s#%d"), *Squad, Copy));

		// Members: npc = a, b, ... or npc_random with npc_in_squad = min, max (the smallest).
		FString Value;
		TArray<FString> Members;
		if (Config->Value(Squad, TEXT("npc"), Value))
		{
			Members = List(Value);
		}
		if (Members.Num() == 0 && Config->Value(Squad, TEXT("npc_random"), Value))
		{
			const TArray<FString> Random = List(Value);
			FString Count;
			int32 N = 1;
			if (Config->Value(Squad, TEXT("npc_in_squad"), Count))
			{
				N = FMath::Max(1, FCString::Atoi(*Count));
			}
			for (int32 I = 0; I < N && Random.Num() > 0; ++I)
			{
				Members.Add(Random[(Seed + I * 7) % Random.Num()]);
			}
		}
		if (Members.Num() == 0)
		{
			continue;
		}

		// Where: the squad's spawn point (a patrol path: its first point, facing the next), or the
		// middle of its smart terrain.
		FVector Position;
		FRotator Facing(0.0f, static_cast<float>(Seed % 360), 0.0f);
		bool bPlaced = false;
		if (Config->Value(Squad, TEXT("spawn_point"), Value))
		{
			if (const TArray<FNoolithAllSpawn::FPatrolPoint>* Path = Spawn->Patrols.Find(Default(Value).ToLower()))
			{
				if (Path->Num() > 0)
				{
					Position = (*Path)[0].Position;
					if (Path->Num() > 1 && !((*Path)[1].Position - Position).IsNearlyZero())
					{
						Facing = ((*Path)[1].Position - Position).GetSafeNormal2D().Rotation();
					}
					bPlaced = true;
				}
			}
		}
		if (!bPlaced && !SmartPosition(Smart, Position))
		{
			continue;
		}

		for (int32 I = 0; I < Members.Num(); ++I)
		{
			const FString Model = MemberModel(Members[I], Seed + I);
			if (Model.IsEmpty())
			{
				continue;
			}
			// The others around the first, a metre and a bit apart.
			FVector At = Position;
			if (I > 0)
			{
				const float Angle = static_cast<float>(I) * 2.39996f + static_cast<float>(Seed % 100) * 0.0628f;
				At += FVector(FMath::Cos(Angle), FMath::Sin(Angle), 0.0f) * (120.0f + 40.0f * static_cast<float>(I / 6));
			}
			Out.Add({FString::Printf(TEXT("%s_%d"), *Squad, I), Model, FTransform(Facing, At)});
		}
	}
	return Out;
}

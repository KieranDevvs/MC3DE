using System.Buffers.Binary;

namespace MC3DE.Formats.Vehicles;

/// <summary>
/// A car's physics tune from its vehicle pack (see docs/formats/vehicle-physics.md). The pack root holds two car-sim
/// tunes (+0xB4 stock, +0xB8 fully upgraded; tag 0x7A1BB8) and two arcade tunes (+0xBC / +0xC0; tag 0x7A1AF0). The
/// game blends each pair by max(0, carcfg +0xDD / 100) (FUN_002C2FF0 → FUN_002E2290). Field offsets come from the
/// tune registrations: car-sim FUN_00261628, engine FUN_00263208, transmission FUN_00267738, drivetrain FUN_002624C0,
/// wheel FUN_0026B078, axle FUN_0026C4E0, aero FUN_0030C2E8 (the car-sim wrapper's class), arcade FUN_002D85A0.
/// Each block is exported as name → value(s), so the engine reads fields by their game names.
/// </summary>
public static class VehiclePhysics
{
    public const uint CarSimTag = 0x007A1BB8, ArcadeTag = 0x007A1AF0, DriverTag = 0x007B0178, DamageTag = 0x007A1AB8,
        ModsTag = 0x007A2590, GeometryTag = 0x007A22F0, StuckTag = 0x007A25C8, ZoneHandlingTag = 0x007A1C78;

    /// <summary>vehMods row lists: (name, pointer offset, rows, row bytes): power 7 × 0x1E (exhaust, headers, intake,
    /// turbo, engine, computer, nitrous), transmission 2 × 0x14, chassis 2 × 0x20, brakes 1 × 0x10, tires 1 × 0x12.</summary>
    private static readonly (string Name, int At, int Count, int Size)[] ModRows =
        [("Power", 0x0C, 7, 0x1E), ("Trans", 0x10, 2, 0x14), ("Chassis", 0x14, 2, 0x20), ("Brakes", 0x18, 1, 0x10), ("Tires", 0x1C, 1, 0x12)];

    /// <summary>vehDamage (pack root +0xA0, tag 0x7A1AB8; registration 0x2D4FA8, keywords at 0x648DA9).</summary>
    private static readonly (string Name, int Offset, int Count)[] Damage =
    [
        ("MaxDamage", 0x0C, 1), ("MedDamage", 0x10, 1), ("ImpactThreshold", 0x14, 1), ("WipeoutThreshold", 0x18, 1),
        ("WeightxferThreshold", 0x1C, 1), ("ExplodeThreshold", 0x20, 1), ("JoltThreshold", 0x24, 1), ("FatalBlow", 0x28, 1),
        ("WipeoutDelay", 0x2C, 1), ("DamageOutDelay", 0x30, 1), ("ExplosionDelay", 0x34, 1), ("ExplodeImpulse", 0x3C, 1),
        // The contact sparks (FUN_002D2CC8 → FUN_001D5410, particles.md "Car contact sparks"): field types 9 (vec4) /
        // 8 (vec3) / 6 (float) in the registration.
        ("SparkStartColor", 0x40, 4), ("SparkEndColor", 0x50, 4), ("SparkVelVar", 0x60, 3), ("RoofSparkVelVar", 0x6C, 3),
        ("SparkLifeTime", 0x78, 1), ("SparkEmitMod", 0x7C, 1), ("SparkSize", 0x80, 1),
    ];

    /// <summary>vehStuck (pack root +0x94, tag 0x7A25C8): the player's stuck watch (owner +0x24, damage.md "Stuck
    /// watch"). Registration FUN_0030EB30: the base FUN_0059F848 names +0x0C..+0x20 (keywords at 0x6765B9..), then
    /// +0x24 / +0x28 (0x64BBFB / 0x64BC0A).</summary>
    private static readonly (string Name, int Offset, int Count)[] Stuck =
    [
        ("TimeThresh", 0x0C, 1), ("PosThresh", 0x10, 1), ("MoveThresh", 0x14, 1), ("Turn", 0x18, 1), ("Rotation", 0x1C, 1),
        ("Translation", 0x20, 1), ("TimeFlipThresh", 0x24, 1), ("StuckMinDropRetriggerTime", 0x28, 1),
    ];

    /// <summary>The Zone handling block (pack root +0x44, tag 0x7A1C78; registration FUN_002E1D60, keywords at
    /// 0x649953..): the tunes the owner update moves toward while Zone is active (FUN_002E1AE8, abilities.md).</summary>
    private static readonly (string Name, int Offset, int Count)[] ZoneHandling =
    [
        ("CenterOfMass", 0x0C, 3), ("SSSValue", 0x18, 1), ("StaticFric", 0x1C, 1), ("SlidingFric", 0x20, 1),
        ("OptSlipPercent", 0x24, 1), ("SteeringLimit", 0x28, 1), ("TurnBias", 0x2C, 1), ("TurnFactor", 0x30, 1),
        ("TurnTorque", 0x34, 1), ("TurnLimit", 0x38, 1), ("TurnDamp", 0x3C, 1), ("LeanFactor", 0x40, 1),
        ("LeanTorque", 0x44, 1), ("LeanLimit", 0x48, 1), ("LeanDamp", 0x4C, 1), ("LeanRate", 0x50, 1),
    ];

    private static readonly (string Name, int Offset, int Count)[] Driver =
    [
        ("SSSThreshold", 0x0C, 1), ("SSSValue", 0x10, 1), ("WheelRange", 0x18, 1), ("FrtWhlAmpDiv", 0x1C, 1),
        ("FrtWhlAmpExp", 0x20, 1), ("SteerRate", 0x30, 1), ("HandbrakeRate", 0x34, 1), ("DriftRate", 0x38, 1),
    ];

    private static readonly (string Name, int Offset, int Count)[] CarSim =
    [
        ("ModelOffset", 0x0C, 3), ("CenterOfMass", 0x18, 3), ("Mass", 0x24, 1), ("Size", 0x28, 3), ("InertiaBox", 0x34, 3),
        ("BoundFriction", 0x40, 1), ("BoundElasticity", 0x44, 1), ("BoundGravity", 0x48, 1), ("AirGravity", 0x4C, 1),
    ];

    private static readonly (string Name, int Offset, int Count)[] Engine =
    [
        ("AngInertia", 0x00, 1), ("MaxHorsePower", 0x04, 1), ("IdleRPM", 0x08, 1), ("OptRPM", 0x0C, 1), ("MaxRPM", 0x10, 1),
        ("EngageRPM", 0x14, 1), ("GCL", 0x18, 1), ("GearChangeThrottle", 0x1C, 1), ("BoostDuration", 0x20, 1), ("BoostHP", 0x24, 1),
    ];

    private static readonly (string Name, int Offset, int Count)[] Trans =
    [
        ("Reverse", 0x04, 1), ("Low", 0x08, 1), ("High", 0x0C, 1), ("UpshiftBias", 0x10, 1), ("DownshiftBiasMin", 0x14, 1),
        ("DownshiftBiasMax", 0x18, 1), ("GearBias", 0x20, 1), ("GearChangeTime", 0x24, 1),
    ];

    private static readonly (string Name, int Offset, int Count)[] Drivetrain =
        [("AngInertia", 0x00, 1), ("BrakeDynamicCoef", 0x04, 1), ("BrakeStaticCoef", 0x08, 1)];

    private static readonly (string Name, int Offset, int Count)[] Wheel =
    [
        ("Radius", 0x04, 1), ("HalfWidth", 0x08, 1), // unregistered; copied to wheel +0x10C / +0x110 by the wheel reset FUN_00267A80
        ("TireDispLimitLat", 0x0C, 1), ("TireDispLimitLong", 0x10, 1), ("TireDampCoefLat", 0x14, 1), ("TireDampCoefLong", 0x18, 1),
        ("SurfaceDragCoefLat", 0x1C, 1), ("SurfaceDragCoefLong", 0x20, 1), ("SteeringLimit", 0x24, 1), ("CamberLimit", 0x28, 1),
        ("WobbleLimit", 0x2C, 1), ("AxleLimit", 0x30, 1), ("BrakeCoef", 0x34, 1), ("HandbrakeCoef", 0x38, 1), ("SteeringOffset", 0x3C, 1),
        ("TravelLimit", 0x40, 1), ("TravelExtent", 0x44, 1), ("SuspensionOffset", 0x48, 1), ("SuspensionLimit", 0x4C, 1),
        ("SuspensionExtent", 0x50, 1), ("SuspensionClamp", 0x54, 1), ("SuspensionFactor", 0x58, 1), ("SuspensionDampCoef", 0x5C, 1),
        ("SuspensionDampFactor", 0x60, 1), ("OptimumSlipPercent", 0x64, 1), ("StaticFric", 0x68, 1), ("SlidingFric", 0x6C, 1),
    ];

    private static readonly (string Name, int Offset, int Count)[] Axle = [("TorqueCoef", 0x00, 1), ("DampCoef", 0x04, 1)];

    private static readonly (string Name, int Offset, int Count)[] Aero =
        [("AngCDamp", 0x04, 3), ("AngVelDamp", 0x10, 3), ("AngVel2Damp", 0x1C, 3), ("Drag", 0x3C, 1), ("DragSlipstream", 0x38, 1), ("Down", 0x2C, 1)];

    // The fluid tune (vehBuoyancy, registration 0x30C89C; read by FUN_00263570, FUN_0030C668 and FUN_0030C6B8).
    private static readonly (string Name, int Offset, int Count)[] Fluid =
        [("Damp", 0x00, 1), ("Current", 0x08, 1), ("Buoyancy", 0x10, 1), ("MinBuoyancy", 0x14, 1), ("SinkRate", 0x18, 1)];

    private static readonly (string Name, int Offset, int Count)[] Arcade =
    [
        ("Turn", 0x0C, 1), ("Drift", 0x10, 1), ("Spin180", 0x14, 1), ("Reverse180", 0x18, 1), ("Yaw", 0x1C, 1), ("Pitch", 0x20, 1),
        ("RollTorque", 0x24, 1), ("Lean", 0x28, 1), ("Wheelie", 0x2C, 1), ("TurnFactor", 0x30, 1), ("TurnLimit", 0x38, 1),
        ("TurnDamp", 0x3C, 1), ("TurnBias", 0x40, 1), ("LeanFactor", 0x44, 1), ("LeanAngle", 0x48, 1), ("LeanAngleMax", 0x4C, 1),
        ("LeanRate", 0x50, 1), ("LeanLimit", 0x54, 1), ("LeanDamp", 0x58, 1), ("LeanImpulseUp", 0x5C, 1), ("LeanImpulseDn", 0x60, 1),
        ("LeanSpeedMin", 0x64, 1), ("LeanSteerLimit", 0x68, 1), ("LeanCOG", 0x6C, 1), ("NosieAngle", 0x70, 1), ("WheelieAngle", 0x74, 1),
        ("WheelieRate", 0x78, 1), ("WheelieLimit", 0x7C, 1), ("WheelieDamp", 0x80, 1), ("RollLimit", 0x84, 1), ("RollDamp", 0x88, 1),
        ("DriftThrust", 0x8C, 1), ("DriftDecay", 0x90, 1), ("WheelieBoostAcc", 0x94, 1), ("WheelieBoostDuration", 0x98, 1),
        ("WobbleFrequency", 0x9C, 1), ("WobbleAmplitude", 0xA0, 1), ("BurnoutRate", 0xA4, 1), ("BurnoutLimit", 0xA8, 1),
        ("BurnoutTurn", 0xAC, 1), ("BurnoutTurnRev", 0xB0, 1), ("BurnoutLean", 0xB4, 1), ("BurnoutGrip", 0xB8, 1),
        ("ReverseAcc", 0xBC, 1), ("ReverseLimit", 0xC0, 1),
    ];

    /// <summary>Reads both tune sets ("Stock" and "Max"), or null when the pack has no car-sim tune.</summary>
    public static Dictionary<string, object>? Read(byte[] data)
    {
        if (data.Length < 0xC4) return null;
        uint baseAddr = U32(data, 0) - 0x80;
        int Ptr(int at)
        {
            if (at < 0 || at + 4 > data.Length) return -1;
            uint p = U32(data, at);
            long off = (long)p - baseAddr;
            return p == 0 || off < 0 || off + 4 > data.Length ? -1 : (int)off;
        }
        // Tags differ by the packer build (CityTags): accept the base set too.
        // Packer builds shift every tag by one of VehicleAudio.TagDeltas (e.g. vp_d_x car-sim 0x7A2EC0).
        bool IsTag(int off, uint tag) => off >= 0 && VehicleAudio.TagDeltas.Any(d => U32(data, off) == tag + d);
        int stock = Ptr(0xB4), max = Ptr(0xB8);
        if (!IsTag(stock, CarSimTag) || !IsTag(max, CarSimTag)) return null;
        int arcStock = Ptr(0xBC), arcMax = Ptr(0xC0);

        Dictionary<string, object> Set(int car, int arcade)
        {
            var set = Block(data, car, CarSim);
            set["DrivetrainType"] = I32(data, car + 0x50);
            // Wrapper (vehCarSim) fields +0x94..+0xDC, blended by FUN_002E0308; their tune names are not registered in
            // the decompiled code, so they are exported by offset ("W94" = +0x94). +0x94/+0x98/+0x9C drive the
            // speed-dependent steering factor (FUN_002DD710).
            for (int off = 0x94; off <= 0xDC; off += 4) set[$"W{off:X2}"] = F(data, car + off);
            void Sub(string name, int at, (string, int, int)[] fields)
            {
                int o = Ptr(car + at);
                if (o >= 0) set[name] = Block(data, o, fields);
            }
            Sub("WheelFront", 0x54, Wheel);
            Sub("WheelBack", 0x58, Wheel);
            Sub("Engine", 0x5C, Engine);
            int t = Ptr(car + 0x60);
            if (t >= 0)
            {
                var trans = Block(data, t, Trans);
                trans["ManualNumGears"] = I32(data, t);
                trans["MaxDownshifts"] = I32(data, t + 0x1C);
                set["Trans"] = trans;
            }
            Sub("Drivetrain", 0x64, Drivetrain);
            Sub("Freetrain", 0x68, Drivetrain);
            Sub("AxleFront", 0x6C, Axle);
            Sub("AxleBack", 0x70, Axle);
            Sub("Aero", 0x74, Aero);
            Sub("Fluid", 0x78, Fluid);
            // The nitro tune (vehZone; car-sim tune +0x80, blended into the car's copy by FUN_002E2290): NitrosMax is the
            // s16 at +0x00 (read by the reset FUN_002DA428), then the floats FUN_002DA5C0 reads (abilities.md).
            int n = Ptr(car + 0x80);
            if (n >= 0)
                set["Nitro"] = new Dictionary<string, object>
                {
                    ["NitrosMax"] = (int)BinaryPrimitives.ReadInt16LittleEndian(data.AsSpan(n)),
                    ["NitroBoostExp"] = F(data, n + 0x04), ["NitroBoostAmount"] = F(data, n + 0x08),
                    ["NitroBoostTime"] = F(data, n + 0x0C), ["NitroFOV"] = F(data, n + 0x10),
                    ["N14"] = F(data, n + 0x14), ["N18"] = F(data, n + 0x18),
                };
            // The slipstream turbo tune (car-sim tune +0x84; read by FUN_002E0CA8 / FUN_002E0B20 / FUN_002E08B0): the
            // keywords near `vehZone` in the string table (turboBoostExp, turboBoostAmount, turboUseTime, ...) are not
            // matched to offsets (no string reference to them), so the fields go out by offset ("S04" = +0x04).
            int ss = Ptr(car + 0x84);
            if (ss >= 0)
            {
                var block = new Dictionary<string, object>();
                for (int off = 0x00; off <= 0x48; off += 4) block[$"S{off:X2}"] = F(data, ss + off);
                set["Slipstream"] = block;
            }
            // The air suspension tune (car-sim tune +0x88, 6 floats, blended by FUN_002CF488; read by FUN_002CED80;
            // vehicle-setup.md "Air suspension"): fields by offset ("R04" = +0x04).
            int air = Ptr(car + 0x88);
            if (air >= 0)
            {
                var block = new Dictionary<string, object>();
                for (int off = 0x00; off <= 0x14; off += 4) block[$"R{off:X2}"] = F(data, air + off);
                set["AirRide"] = block;
            }
            // The hydraulics tune (car-sim tune +0x8C, 11 floats, defaults FUN_002D9D58, blended by FUN_002D9DB0; read by
            // FUN_002D9428 / FUN_002D9650 / FUN_002D9A00 and the patterns FUN_002D8CA0..; vehicle-setup.md "Hydraulics"):
            // no keywords are matched, so the fields go out by offset ("H04" = +0x04).
            int hy = Ptr(car + 0x8C);
            if (hy >= 0)
            {
                var block = new Dictionary<string, object>();
                for (int off = 0x00; off <= 0x28; off += 4) block[$"H{off:X2}"] = F(data, hy + off);
                set["Hydraulics"] = block;
            }
            // The AI driving tune (car-sim tune +0x90, tag 0x7A2540, ten floats): its keywords are not matched to offsets,
            // so the fields go out by offset ("A04" = +0x04). Readers: the opponent racer FUN_00404700 (+0x04 corner
            // speed), FUN_00404648 (+0x10), the AI driver FUN_00417B28 (+0x14 steer gain, +0x18 steer exponent),
            // FUN_00417C10 (+0x0C slide steer) and FUN_00417300 (+0x28).
            int ai = Ptr(car + 0x90);
            if (ai >= 0)
            {
                var block = new Dictionary<string, object>();
                for (int off = 0x04; off <= 0x28; off += 4) block[$"A{off:X2}"] = F(data, ai + off);
                set["Ai"] = block;
            }
            if (IsTag(arcade, ArcadeTag)) set["Arcade"] = Block(data, arcade, Arcade);
            return set;
        }

        var result = new Dictionary<string, object> { ["Stock"] = Set(stock, arcStock), ["Max"] = Set(max, arcMax) };
        // Driver tune (pack root +0x98, tag 0x7B0178; registration FUN_0050F780): read by the player controller
        // (controller +0x30) for steering and handbrake shaping.
        int drv = Ptr(0x98);
        if (IsTag(drv, DriverTag)) result["Driver"] = Block(data, drv, Driver);
        // vehDamage (pack root +0xA0): the collision damage accumulator's limits (damage.md "Collision damage").
        int dmg = Ptr(0xA0);
        if (IsTag(dmg, DamageTag)) result["Damage"] = Block(data, dmg, Damage);
        // vehStuck (pack root +0x94): the stuck watch's thresholds (the player set-up 0x50C218 hands it to FUN_0030DF40).
        int stk = Ptr(0x94);
        if (IsTag(stk, StuckTag)) result["Stuck"] = Block(data, stk, Stuck);
        // The Zone handling block (pack root +0x44).
        int zone = Ptr(0xC4);
        if (IsTag(zone, ZoneHandlingTag)) result["ZoneHandling"] = Block(data, zone, ZoneHandling);
        // The body geometry (pack root +0xA4, tag 0x7A22F0; the car model keeps it at +0x314, FUN_002F6BF8): its
        // registration is not found, so the floats go out by offset ("G0C" = +0x0C). Readers: the wheel-arch clearance
        // FUN_00301398 (+0x1C front / +0x20 rear) and the upgraded air suspension's depths FUN_002E2300 (+0x0C front /
        // +0x10 rear, +0x24, +0x30).
        int geo = Ptr(0xA4);
        if (IsTag(geo, GeometryTag))
        {
            var block = new Dictionary<string, object>();
            for (int off = 0x0C; off <= 0x30; off += 4) block[$"G{off:X2}"] = F(data, geo + off);
            result["Geometry"] = block;
        }
        // vehMods (pack root +0xC8, tag 0x7A2590): the performance upgrades' per-part rows (FUN_0030D5C8..FUN_0030D9C0),
        // each a list of s16: +0x00 the category, +0x02 the level count, +0x04..+0x0A the percentage at levels 0..3
        // (`L1Percentage` +0x06, `L2Percentage` +0x08; defaults 0 / 50 / 100 / 100, FUN_0030C980), then the stat
        // weights from +0x0C (vehicle-physics.md "Performance upgrades").
        int mods = Ptr(0xC8);
        if (IsTag(mods, ModsTag))
        {
            var m = new Dictionary<string, object>();
            foreach (var (name, at, count, size) in ModRows)
            {
                int rows = Ptr(mods + at);
                if (rows < 0) continue;
                var list = new List<int[]>();
                for (int r = 0; r < count; r++)
                {
                    var row = new int[size / 2];
                    for (int i = 0; i < row.Length; i++)
                        row[i] = BinaryPrimitives.ReadInt16LittleEndian(data.AsSpan(rows + r * size + 2 * i));
                    list.Add(row);
                }
                m[name] = list;
            }
            result["Mods"] = m;
        }
        return result;
    }

    private static Dictionary<string, object> Block(byte[] d, int o, (string Name, int Offset, int Count)[] fields)
    {
        var map = new Dictionary<string, object>();
        foreach (var (name, offset, count) in fields)
        {
            if (o + offset + 4 * count > d.Length) continue;
            map[name] = count == 1 ? F(d, o + offset) : Enumerable.Range(0, count).Select(i => F(d, o + offset + 4 * i)).ToArray();
        }
        return map;
    }

    private static uint U32(byte[] d, int o) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(o));
    private static int I32(byte[] d, int o) => BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(o));
    private static float F(byte[] d, int o) => BinaryPrimitives.ReadSingleLittleEndian(d.AsSpan(o));
}

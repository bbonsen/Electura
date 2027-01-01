# Makes the databases beside this file, with SQLite itself as the writer. All parts in them are made up.
#   python3 make.py
import os, shutil, sqlite3

here = os.path.dirname(os.path.abspath(__file__))

def fresh(name, page=512):
    path = os.path.join(here, name)
    for end in ("", "-wal", "-shm"):
        if os.path.exists(path + end):
            os.remove(path + end)
    db = sqlite3.connect(path)
    db.execute(f"PRAGMA page_size={page}")
    return path, db

# Small pages, so that few parts make a tree of several levels and long texts go on in other pages.
path, db = fresh("parts.sqlite")
db.execute('CREATE TABLE Resistors ("Part ID" TEXT PRIMARY KEY, Value TEXT, Symbols TEXT, Footprints TEXT, Description TEXT, MPN TEXT, Tolerance REAL, Shelf INTEGER)')
db.executemany("INSERT INTO Resistors VALUES (?,?,?,?,?,?,?,?)", [
    (f"EX-R-{i:04}", f"{i}R", "Device:R;Device:R_US", "Resistor_SMD:R_0603_1608Metric", "Made up. " * (200 if i == 7 else 1), f"XR-{i}", i / 4, -i * 1000) for i in range(1, 301)])
db.execute("ALTER TABLE Resistors ADD COLUMN Status TEXT DEFAULT 'Active'")
db.execute("UPDATE Resistors SET Status = 'Obsolete' WHERE \"Part ID\" = 'EX-R-0300'")
db.execute("DELETE FROM Resistors WHERE Value IN ('20R', '21R')")
db.execute("CREATE TABLE Chips (id INTEGER PRIMARY KEY, Number TEXT, Name TEXT, Symbol TEXT, Both TEXT AS (Number || ' ' || Name), Footprint TEXT)")
db.execute("INSERT INTO Chips (id, Number, Name, Symbol, Footprint) VALUES (41, 'EX-U-1', 'Amplifier µA', 'Own:AMP', 'Own:SOT')")
db.execute("CREATE TABLE Notes (text TEXT)")
db.execute("CREATE TABLE Odd (Number TEXT PRIMARY KEY) WITHOUT ROWID")
db.execute("CREATE VIEW Seen AS SELECT * FROM Chips")
db.commit()
db.close()

path, db = fresh("wide.sqlite", 1024)
db.execute("PRAGMA encoding='UTF-16le'")
db.execute("CREATE TABLE parts (Number INTEGER PRIMARY KEY, Value TEXT)")
db.execute("INSERT INTO parts VALUES (7, '4,7 kΩ')")
db.commit()
db.close()

# One that is still open: the last changes are only in the file beside it.
path, db = fresh("open.sqlite")
db.execute("PRAGMA journal_mode=WAL")
db.execute("PRAGMA wal_autocheckpoint=0")
db.execute("CREATE TABLE parts (Number TEXT, Value TEXT)")
db.execute("INSERT INTO parts VALUES ('A', 'old')")
db.commit()
db.execute("PRAGMA wal_checkpoint(TRUNCATE)")
db.execute("UPDATE parts SET Value = 'new'")
db.commit()
db.execute("INSERT INTO parts VALUES ('B', 'later')")
db.commit()
for end in ("", "-wal"):
    shutil.copy(path + end, path + end + ".copy")
db.close()
for end in ("", "-wal"):
    os.replace(path + end + ".copy", path + end)
if os.path.exists(path + "-shm"):
    os.remove(path + "-shm")

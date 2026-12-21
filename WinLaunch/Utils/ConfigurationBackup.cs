using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Xml;

namespace WinLaunch
{
    internal static class ConfigurationBackup
    {
        // The data now shares a directory with the executable. Never archive or replace the root.
        private static readonly string[] Files = { AppPaths.SettingsPath, AppPaths.ItemsPath };
        private static readonly string[] Folders = { AppPaths.ThemePath, AppPaths.LinkCachePath, AppPaths.IconCachePath, AppPaths.BackupPath };

        public static void Create(string archive)
        {
            string staging = Path.Combine(AppPaths.Root, Path.GetRandomFileName());
            Directory.CreateDirectory(staging);
            try
            {
                foreach (string file in Files)
                    if (File.Exists(file))
                        File.Copy(file, Path.Combine(staging, Path.GetFileName(file)));

                foreach (string folder in Folders)
                    if (Directory.Exists(folder))
                        MiscUtils.DirectoryCopy(folder, Path.Combine(staging, Path.GetFileName(folder)), true);

                string zip = archive + "." + Path.GetRandomFileName();
                try
                {
                    ZipFile.CreateFromDirectory(staging, zip);
                    File.Copy(zip, archive, true);
                }
                finally
                {
                    File.Delete(zip);
                }
            }
            finally
            {
                Directory.Delete(staging, true);
            }
        }

        public static void Restore(string archive)
        {
            string staging = Path.Combine(AppPaths.Root, Path.GetRandomFileName());
            string previous = Path.Combine(AppPaths.Root, Path.GetRandomFileName());
            Directory.CreateDirectory(staging);
            try
            {
                ZipFile.ExtractToDirectory(archive, staging);
                using (var reader = XmlReader.Create(Path.Combine(staging, Path.GetFileName(AppPaths.SettingsPath))))
                {
                    if (!reader.IsStartElement("Settings"))
                        throw new InvalidDataException("Settings.xml");
                    while (reader.Read()) { }
                }

                // Move only known data paths, keeping the previous configuration until all moves succeed.
                Directory.CreateDirectory(previous);
                var undo = new Stack<Action>();
                try
                {
                    foreach (string file in Files)
                        Replace(file, staging, previous, File.Exists, File.Move, undo);
                    foreach (string folder in Folders)
                        Replace(folder, staging, previous, Directory.Exists, Directory.Move, undo);
                }
                catch
                {
                    while (undo.Count > 0)
                        undo.Pop()();
                    throw;
                }
                finally
                {
                    if (undo.Count == 0)
                        Directory.Delete(previous);
                }
                if (undo.Count > 0)
                    Directory.Delete(previous, true);
            }
            finally
            {
                Directory.Delete(staging, true);
            }
        }

        private static void Replace(string path, string staging, string previous, Func<string, bool> exists,
            Action<string, string> move, Stack<Action> undo)
        {
            string name = Path.GetFileName(path);
            string old = Path.Combine(previous, name);
            string next = Path.Combine(staging, name);
            if (exists(path))
            {
                move(path, old);
                undo.Push(() => move(old, path));
            }
            if (exists(next))
            {
                move(next, path);
                undo.Push(() => move(path, next));
            }
        }
    }
}

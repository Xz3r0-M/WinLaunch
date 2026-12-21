using System;
using System.Collections.Generic;
using System.IO;

namespace WinLaunch
{
    internal static class AppPaths
    {
        public static readonly string Root = AppDomain.CurrentDomain.BaseDirectory;
        public static readonly string DataRoot = Path.Combine(Root, "Data");
        public static readonly string SettingsPath = Path.Combine(DataRoot, "Settings.xml");
        public static readonly string ItemsPath = Path.Combine(DataRoot, "Items.xml");
        public static readonly string ThemePath = Path.Combine(DataRoot, "CurrentTheme");
        public static readonly string LinkCachePath = Path.Combine(DataRoot, "LinkCache");
        public static readonly string IconCachePath = Path.Combine(DataRoot, "IconCache");
        public static readonly string BackupPath = Path.Combine(DataRoot, "ICBackup");
        public static readonly string EulaPath = Path.Combine(DataRoot, "EulaAccepted");

        private static readonly string[] DataFiles = { "Settings.xml", "Items.xml", "EulaAccepted" };
        private static readonly string[] DataDirectories = { "CurrentTheme", "LinkCache", "IconCache", "ICBackup" };

        public static void Initialize()
        {
            Directory.CreateDirectory(DataRoot);

            // Keep the current Data directory as the source of truth. If it is empty,
            // migrate data from the previous root/AppData layouts without overwriting anything.
            if (!File.Exists(SettingsPath) && !File.Exists(ItemsPath))
            {
                string oldRoot = Root;
                string oldAppData = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "WinLaunch");

                if (HasKnownData(oldRoot))
                {
                    CopyKnownData(oldRoot, DataRoot);
                    RemoveMigratedRootData(oldRoot);
                }
                else if (Directory.Exists(oldAppData))
                {
                    CopyKnownData(oldAppData, DataRoot);
                }
            }
        }

        private static bool HasKnownData(string directory)
        {
            foreach (string file in DataFiles)
                if (File.Exists(Path.Combine(directory, file)))
                    return true;

            foreach (string folder in DataDirectories)
                if (Directory.Exists(Path.Combine(directory, folder)))
                    return true;

            return false;
        }

        private static void CopyKnownData(string source, string destination)
        {
            Directory.CreateDirectory(destination);

            foreach (string file in DataFiles)
            {
                string sourceFile = Path.Combine(source, file);
                string destinationFile = Path.Combine(destination, file);
                if (File.Exists(sourceFile) && !File.Exists(destinationFile))
                    File.Copy(sourceFile, destinationFile);
            }

            foreach (string folder in DataDirectories)
            {
                string sourceFolder = Path.Combine(source, folder);
                string destinationFolder = Path.Combine(destination, folder);
                if (Directory.Exists(sourceFolder))
                    CopyDirectory(sourceFolder, destinationFolder);
            }
        }

        private static void RemoveMigratedRootData(string source)
        {
            foreach (string file in DataFiles)
            {
                string path = Path.Combine(source, file);
                if (File.Exists(path))
                    File.Delete(path);
            }

            foreach (string folder in DataDirectories)
            {
                string path = Path.Combine(source, folder);
                if (Directory.Exists(path))
                    Directory.Delete(path, true);
            }
        }

        private static void CopyDirectory(string source, string destination)
        {
            Directory.CreateDirectory(destination);
            foreach (string directory in Directory.GetDirectories(source, "*", SearchOption.AllDirectories))
                Directory.CreateDirectory(directory.Replace(source, destination));

            foreach (string file in Directory.GetFiles(source, "*", SearchOption.AllDirectories))
            {
                string target = file.Replace(source, destination);
                string parent = Path.GetDirectoryName(target);
                if (!Directory.Exists(parent))
                    Directory.CreateDirectory(parent);
                if (!File.Exists(target))
                    File.Copy(file, target);
            }
        }
    }
}

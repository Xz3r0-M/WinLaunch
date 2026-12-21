using System;
using System.IO;

namespace WinLaunch
{
    internal static class AppPaths
    {
        public static readonly string Root = AppDomain.CurrentDomain.BaseDirectory;
        public static readonly string SettingsPath = Path.Combine(Root, "Settings.xml");
        public static readonly string ItemsPath = Path.Combine(Root, "Items.xml");
        public static readonly string ThemePath = Path.Combine(Root, "CurrentTheme");
        public static readonly string LinkCachePath = Path.Combine(Root, "LinkCache");
        public static readonly string IconCachePath = Path.Combine(Root, "IconCache");
        public static readonly string BackupPath = Path.Combine(Root, "ICBackup");

        public static void Initialize()
        {
            // Migrate data from older layouts once, without deleting the source.
            if (!File.Exists(SettingsPath) && !File.Exists(ItemsPath))
            {
                string oldAppData = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "WinLaunch");
                if (Directory.Exists(oldAppData))
                    CopyDirectory(oldAppData, Root);
                else if (Directory.Exists(Path.Combine(Root, "Data")))
                    CopyDirectory(Path.Combine(Root, "Data"), Root);
            }

            Directory.CreateDirectory(Root);
        }

        private static void CopyDirectory(string source, string destination)
        {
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

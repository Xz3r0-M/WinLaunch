using System;
using System.Collections.Generic;
using System.IO;
using System.Xml;
using System.Xml.Serialization;

namespace WinLaunch
{
    /// <summary>
    /// Version-tolerant container for all top-level launchpad boards.
    /// Older releases wrote a bare List&lt;ICItem&gt;; those files are still loaded
    /// by ItemCollection and are treated as the main board.
    /// </summary>
    [XmlRoot("LaunchpadData")]
    public class LaunchpadData
    {
        public List<ICItem> MainItems { get; set; }
        public List<ICItem> LeftDrawerItems { get; set; }
        public List<ICItem> RightDrawerItems { get; set; }
        public List<ICItem> TopDrawerItems { get; set; }

        public LaunchpadData()
        {
            MainItems = new List<ICItem>();
            LeftDrawerItems = new List<ICItem>();
            RightDrawerItems = new List<ICItem>();
            TopDrawerItems = new List<ICItem>();
        }
    }

    internal static class DrawerDataStore
    {
        public static bool TryLoad(string path, out LaunchpadData data)
        {
            data = null;
            if (!File.Exists(path))
                return false;

            try
            {
                using (FileStream stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read))
                using (XmlReader reader = XmlReader.Create(stream))
                {
                    XmlSerializer serializer = new XmlSerializer(typeof(LaunchpadData));
                    data = serializer.Deserialize(reader) as LaunchpadData;
                }

                if (data == null)
                    return false;

                if (data.MainItems == null) data.MainItems = new List<ICItem>();
                if (data.LeftDrawerItems == null) data.LeftDrawerItems = new List<ICItem>();
                if (data.RightDrawerItems == null) data.RightDrawerItems = new List<ICItem>();
                if (data.TopDrawerItems == null) data.TopDrawerItems = new List<ICItem>();
                return true;
            }
            catch
            {
                data = null;
                return false;
            }
        }

        public static void Save(string path, LaunchpadData data)
        {
            string directory = Path.GetDirectoryName(path);
            if (!string.IsNullOrEmpty(directory))
                Directory.CreateDirectory(directory);

            using (FileStream stream = new FileStream(path, FileMode.Create, FileAccess.Write, FileShare.None))
            using (XmlWriter writer = XmlWriter.Create(stream, new XmlWriterSettings { Indent = true }))
            {
                XmlSerializer serializer = new XmlSerializer(typeof(LaunchpadData));
                serializer.Serialize(writer, data);
            }
        }
    }
}

using System;
using System.Collections;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Resources;
using System.Windows.Data;

namespace WinLaunch
{
    public class TranslationSource : INotifyPropertyChanged
    {
        private static readonly TranslationSource instance = new TranslationSource();
        private readonly Dictionary<string, Dictionary<string, string>> translations = new Dictionary<string, Dictionary<string, string>>(StringComparer.OrdinalIgnoreCase);
        private CultureInfo currentCulture;

        private TranslationSource()
        {
        }

        public static TranslationSource Instance
        {
            get { return instance; }
        }

        public static IEnumerable<CultureInfo> GetAvailableCultures()
        {
            List<CultureInfo> result = new List<CultureInfo>();
            string languageRoot = Path.Combine(AppPaths.Root, "language");
            if (!Directory.Exists(languageRoot))
                return result;

            foreach (string directory in Directory.GetDirectories(languageRoot))
            {
                try
                {
                    CultureInfo culture = CultureInfo.GetCultureInfo(Path.GetFileName(directory));
                    if (Instance.LoadCulture(culture))
                        result.Add(culture);
                }
                catch (CultureNotFoundException) { }
            }

            return result;
        }

        private bool LoadCulture(CultureInfo culture)
        {
            string cultureName = culture.Name;
            if (translations.ContainsKey(cultureName))
                return translations[cultureName].Count > 0;

            string path = Path.Combine(AppPaths.Root, "language", cultureName, "WinLaunch.resources.dll");
            if (!File.Exists(path))
                return false;

            try
            {
                Assembly assembly = Assembly.LoadFrom(path);
                string resourceName = null;
                foreach (string name in assembly.GetManifestResourceNames())
                {
                    if (name.EndsWith(".resources", StringComparison.OrdinalIgnoreCase))
                    {
                        resourceName = name;
                        break;
                    }
                }

                if (resourceName == null)
                    return false;

                Dictionary<string, string> values = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                using (Stream stream = assembly.GetManifestResourceStream(resourceName))
                using (ResourceReader reader = new ResourceReader(stream))
                {
                    IDictionaryEnumerator entries = reader.GetEnumerator();
                    while (entries.MoveNext())
                    {
                        string key = entries.Key as string;
                        string value = entries.Value as string;
                        if (key != null && value != null)
                            values[key] = value;
                    }
                }

                translations[cultureName] = values;
                return values.Count > 0;
            }
            catch
            {
                return false;
            }
        }

        public string this[string key]
        {
            get
            {
                if (currentCulture != null && LoadCulture(currentCulture) && translations[currentCulture.Name].TryGetValue(key, out string value))
                    return value;

                return Properties.Resources.ResourceManager.GetString(key, currentCulture);
            }
        }

        public System.Windows.FlowDirection direction
        {
            get
            {
                if (CurrentCulture == null)
                    return System.Windows.FlowDirection.LeftToRight;

                return CurrentCulture.TextInfo.IsRightToLeft
                    ? System.Windows.FlowDirection.RightToLeft
                    : System.Windows.FlowDirection.LeftToRight;
            }
        }

        public CultureInfo CurrentCulture
        {
            get { return currentCulture; }
            set
            {
                if (currentCulture == value)
                    return;

                currentCulture = value;
                if (currentCulture != null)
                    LoadCulture(currentCulture);

                var @event = PropertyChanged;
                if (@event != null)
                    @event.Invoke(this, new PropertyChangedEventArgs(string.Empty));
            }
        }

        public event PropertyChangedEventHandler PropertyChanged;
    }

    public class LocExtension : Binding
    {
        public LocExtension(string name)
            : base("[" + name + "]")
        {
            Mode = BindingMode.OneWay;
            Source = TranslationSource.Instance;
        }
    }

    public class LocFlowExtension : Binding
    {
        public LocFlowExtension()
            : base(".direction")
        {
            Mode = BindingMode.OneWay;
            Source = TranslationSource.Instance;
        }
    }
}

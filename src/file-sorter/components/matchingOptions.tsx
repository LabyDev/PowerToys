import { useEffect, useState } from "react";
import { Checkbox, Stack, Text, Title } from "@mantine/core";
import { useTranslation } from "react-i18next";
import {
  getFileSorterSettings,
  setFileSorterCaseSensitive,
  setFileSorterAutoGroupSimilar,
  setFileSorterSubstringMatch,
} from "../../core/api/fileSorterApi";

interface MatchingOptionsProps {
  disabled: boolean;
  replanPreview: () => Promise<void>;
}

const MatchingOptions = ({ disabled, replanPreview }: MatchingOptionsProps) => {
  const { t } = useTranslation();
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [autoGroupSimilar, setAutoGroupSimilar] = useState(false);
  const [substringMatch, setSubstringMatch] = useState(false);

  useEffect(() => {
    getFileSorterSettings()
      .then((s) => {
        setCaseSensitive(s.caseSensitive);
        setAutoGroupSimilar(s.autoGroupSimilar);
        setSubstringMatch(s.substringMatch);
      })
      .catch(console.error);
  }, []);

  const handleCaseSensitiveChange = async (checked: boolean) => {
    setCaseSensitive(checked);
    await setFileSorterCaseSensitive(checked);
    await replanPreview();
  };

  const handleAutoGroupSimilarChange = async (checked: boolean) => {
    setAutoGroupSimilar(checked);
    await setFileSorterAutoGroupSimilar(checked);
    await replanPreview();
  };

  const handleSubstringMatchChange = async (checked: boolean) => {
    setSubstringMatch(checked);
    await setFileSorterSubstringMatch(checked);
    await replanPreview();
  };

  return (
    <Stack gap="xs">
      <Title order={6}>{t("fileSorter.matchingOptions.title")}</Title>
      <Text size="xs" c="dimmed">
        {t("fileSorter.matchingOptions.description")}
      </Text>
      <Checkbox
        size="xs"
        label={t("fileSorter.matchingOptions.caseSensitiveLabel")}
        checked={caseSensitive}
        onChange={(e) => handleCaseSensitiveChange(e.currentTarget.checked)}
        disabled={disabled}
      />
      <Checkbox
        size="xs"
        label={t("fileSorter.matchingOptions.autoGroupSimilarLabel")}
        description={t(
          "fileSorter.matchingOptions.autoGroupSimilarDescription",
        )}
        checked={autoGroupSimilar}
        onChange={(e) => handleAutoGroupSimilarChange(e.currentTarget.checked)}
        disabled={disabled}
      />
      <Checkbox
        size="xs"
        label={t("fileSorter.matchingOptions.substringMatchLabel")}
        description={t(
          "fileSorter.matchingOptions.substringMatchDescription",
        )}
        checked={substringMatch}
        onChange={(e) => handleSubstringMatchChange(e.currentTarget.checked)}
        disabled={disabled}
      />
    </Stack>
  );
};

export default MatchingOptions;

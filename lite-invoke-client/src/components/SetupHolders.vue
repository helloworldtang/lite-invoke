<script setup lang="ts">
import { useDialog, useMessage } from 'naive-ui'
import { bindUiApis } from '../composables/ui'

bindUiApis(useDialog(), useMessage())
</script>

<template>
  <span style="display: none" />
</template>

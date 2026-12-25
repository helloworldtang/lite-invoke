<script setup lang="ts">
import { useMessage } from 'naive-ui'
import { bindUiApis } from '../composables/ui'

bindUiApis(useMessage())
</script>

<template>
  <span style="display: none" />
</template>

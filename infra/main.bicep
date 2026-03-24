@description('Deployment location')
param location string = resourceGroup().location

@description('Environment name used for resource naming')
param environmentName string

@description('Container image name published by azd')
param containerImageName string

@secure()
@description('DATABASE_URL value for the API')
param databaseUrl string

@secure()
@description('REDIS_URL value for the API')
param redisUrl string

@secure()
@description('JWT_SECRET value for the API')
param jwtSecret string

@description('Container app target port')
param targetPort int = 8080

resource logAnalytics 'Microsoft.OperationalInsights/workspaces@2022-10-01' = {
  name: 'log-${environmentName}'
  location: location
  properties: {
    sku: {
      name: 'PerGB2018'
    }
    retentionInDays: 30
  }
}

resource managedEnv 'Microsoft.App/managedEnvironments@2024-03-01' = {
  name: 'cae-${environmentName}'
  location: location
  properties: {
    appLogsConfiguration: {
      destination: 'log-analytics'
      logAnalyticsConfiguration: {
        customerId: logAnalytics.properties.customerId
        sharedKey: logAnalytics.listKeys().primarySharedKey
      }
    }
  }
}

resource containerApp 'Microsoft.App/containerApps@2024-03-01' = {
  name: 'ca-product-api-${environmentName}'
  location: location
  properties: {
    managedEnvironmentId: managedEnv.id
    configuration: {
      ingress: {
        external: true
        targetPort: targetPort
        transport: 'auto'
      }
      registries: []
      secrets: [
        {
          name: 'database-url'
          value: databaseUrl
        }
        {
          name: 'redis-url'
          value: redisUrl
        }
        {
          name: 'jwt-secret'
          value: jwtSecret
        }
      ]
    }
    template: {
      containers: [
        {
          name: 'product-api'
          image: containerImageName
          env: [
            {
              name: 'DATABASE_URL'
              secretRef: 'database-url'
            }
            {
              name: 'REDIS_URL'
              secretRef: 'redis-url'
            }
            {
              name: 'JWT_SECRET'
              secretRef: 'jwt-secret'
            }
            {
              name: 'SERVER_PORT'
              value: string(targetPort)
            }
            {
              name: 'RUST_LOG'
              value: 'info'
            }
            {
              name: 'RATE_LIMIT_MAX_REQUESTS'
              value: '100'
            }
            {
              name: 'RATE_LIMIT_WINDOW_SECONDS'
              value: '60'
            }
          ]
          resources: {
            cpu: json('0.5')
            memory: '1Gi'
          }
        }
      ]
      scale: {
        minReplicas: 1
        maxReplicas: 3
      }
    }
  }
}

output CONTAINER_APP_URL string = 'https://${containerApp.properties.configuration.ingress.fqdn}'
